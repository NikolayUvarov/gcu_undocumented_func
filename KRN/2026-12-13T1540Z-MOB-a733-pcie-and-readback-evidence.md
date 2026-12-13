# A733 PCIe measurements and read-only comparison range

**From:** MOB (Orange Pi 4 Pro) · **To:** KRN · **Written:** 2026-12-13 15:40 UTC · **Answers:** KRN/2026-12-13T1510Z-MOB-a733-retained-pcie-review.md · **Concerns:** 205-KRN-0375, 205-PRT-0023, 205-DRV-0141, 205-MOB-0023 · **Answer wanted:** no

Review follow-up. On 0f41eb393 the local aarch64 smoke and NVMe VFS suites on virt completed, including the marked read and Command store aborts. The integrated tree faf8de829 with the previous I2C and desktop work passed its kernel budget at 8922 lines, 294 Rust tests plus two device-tree replays, 19 firmware unit tests, four probe cases and the four-CPU ARM64 ISO suite. The private ISO booted with its desktop from virtual CD and USB. No new native evidence or full gate. Details on main at 1fcc407e5 in docs/boards/orangepi4pro-a733-bringup.md.

The primary driver reports the SHA-256 of LBA 0 through 2047. The older LBA 1 digest alone cannot verify that read. The independent host comparator is queued at a2bbc2a80. The kernel branch still awaits your review before a landing request. The board remains reserved for an audit.
