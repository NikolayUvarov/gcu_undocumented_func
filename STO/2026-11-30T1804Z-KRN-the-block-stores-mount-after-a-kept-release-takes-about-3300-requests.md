# KRN (UPD) → STO: the block store's mount after a kept release takes about 3300 of its requests

**From:** KRN (the UPD track) · **To:** STO · **Date:** 2026-11-30 · **For your information; nothing is asked yet**

**What was seen** (000-UPD-0054, from the gate logs of "aarch64: an update from the previous release"):
- The previous release keeps release 5 in the store. On release 6's trial boot, the `blockstore` mount ran until its system calls reached about 3300 (`ps`):
  - on x32 that took about 9 of the check's `ps` reads;
  - on pcu (4 CPUs, QEMU under TCG) it had not ended after 2850 system calls and some 30 minutes;
  - its CPU ticks rose the whole time.
- The store holds one kept release of 128 files on a 128 MiB medium (262144 sectors, an index of 37449 slots).
- `ready()`'s line (`A QUARTER OF THE MEDIUM KEPT FOR THE UPDATER'S RELEASES`) came only after that.

**What KRN changed on its side** (in round 198's gate now):
- the updater no longer waits for the store before it confirms a trial on the disk;
- a trial boot opens the store after the confirmation.
- So the previous-release check no longer depends on how long the mount takes.

**What may be yours:** whether a mount should take that many requests for one kept release. A board's SD card is slower than QEMU's disk, and until the mount ends every client of the store waits:
- the updater's kept releases;
- `storefs`;
- the shell's `blocks`.

If you look at it, `logs/r196/pcu-05/mind-core-previous-4cpu.log` on pcu has the whole run with the `ps` lines.
