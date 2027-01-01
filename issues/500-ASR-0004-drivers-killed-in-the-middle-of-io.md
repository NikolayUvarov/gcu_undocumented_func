# 500-ASR-0004 — Disk drivers stopped in the middle of their work

**Type:** tests (the suite `drvkill` of `tests/qemu_smoke.py`, `tests/writes_stub`) · **Owner:** `ASR` · **Priority:** P2 · **Status:** in progress (2026-12-31) · **Blocked by:** — · **Roadmap:** Assurance, "fault injection" · **Constitution:** MC-6.3, MC-6.6, MC-12.2

## Problem

A driver may end at any moment: a fault of its own, a kill, `svc restart`. Recovery must bring the state of the process, the device, its queues and the published data back together (MC-6.3), and a request without an answer may or may not have been done (MC-6.6). The suites restarted the disk drivers while nothing was asked of them (`ahci`, `nvmeagain`), and `usb_storage` once in the middle of a command (000-DRV-0181). Nothing stopped them again and again under a program that writes.

## What it does

The suite starts the machine from a disk behind each driver in turn, slowed down to 6 MB/s so that a request is in the drive at nearly every stop: `ata`, `ahci`, `nvme` and `usb_storage` on x86-64, `virtio_blk`, `nvme` and `usb_storage` on aarch64. On both, `usb_host` is stopped too, with the boot stick behind it.

`tests/writes_stub`, started with a file named `check.bin`, does three things without a pause:

- it writes files of 1 to 40 KiB, sixteen names in turn, and reads each back eight files later;
- it writes over the four 16 KiB regions of one file in turn, after it has read a few bytes of the region, and reads the region back;
- it ends at the first byte that is not its own. An error it says, and tries the same call again until it works.

Meanwhile the driver is stopped twelve times at random moments, eight by `kill` and four by `svc restart`; `usb_host` three times, since each stop takes `usb_storage` with it, and `init` restarts a service three times a minute. `MIND_FUZZ_SEED` (5004) changes the moments. What the disk is doing at them is not repeated by the seed.

At the end the suite looks at five things:

1. the program is still running, and it has met no error, except where a driver came back later than `vfs_server` waits for it (see below);
2. `vfs_server` found the same medium behind each new driver;
3. the free memory is back, within 256 KiB of what it was after the first stop;
4. the volume is clean by `fsck.fat` on the host;
5. every file is whole on the host, but the one being written when the machine was restarted.

**What a pass says:** these stops, at these moments, did no harm. It is not a proof (MC-12.2). QEMU's disks finish or drop a request at once when their controller is reset; a real drive may do otherwise. No power is lost here: that is 351-ASR-0005.

## Found

**The boot disk closed for good.** The driver died while a program wrote over a place it had just read. `vfs_server` compared its unchanged copies of those sectors with the disk, met the new data that had already reached it, and took the disk for another one: `CAME BACK WITH ANOTHER MEDIUM: ITS VOLUMES ARE CLOSED`. No file could be read and no program started until the machine was restarted. On the system before the mend this came at the 2nd stop on AHCI and at the 8th on IDE; NVMe got through its twelve. Mended in `vfs_server/src/disk.rs` as [000-KRN-0486](000-KRN-0486-a-disk-whose-driver-died-in-a-write.md), the number the kernel track gave; `tests/vfs_cache_host.rs` has the case, and one more: the same copies were read as the file's data after a request that failed halfway.

## A driver that comes back late

`vfs_server` waits for a driver that was started again: it lends its buffer and reads the medium every 20 ms, and gives up when a try fails with 2 s gone (`back_waiting`, 000-KRN-0253). The request then fails, and so do the ones behind it for the next half second. A driver that answers, but has no windows from `init` for 2 s, therefore gives its clients an error. A return that takes longer inside one try gives none.

**Seen once.** In the group on x32 on 2026-12-31, at a load of 55 on 32 CPUs under TCG, the program had `Io` after the second stop of `ata`, and the shell was told that the disk did not answer. The first form of the suite called that a failure. The machine's log was not kept, so the time of that return is not known.

**Not repeated on LEG9.** A driver is back there in 0.05 to 0.3 s. Two emulators held to one host CPU had returns of 3.7 and 4.1 s, and three on one CPU 4.2, 4.2 and 5.3 s (`ata`, seeds 5004 to 5008); `ahci` and `nvme` 2.6 s (seeds 5010 and 5011). None of these runs had an error.

**The suite's rule now.** An error is accepted only when `vfs_server`'s own log shows a return of 2 s or more, or a disk said not to answer. The same call must then work again, and all the other checks stand. An error beside quick returns fails the suite and prints the log. The PASS line names the longest return and the number of errors.

**Another way to an error, closed.** A driver stopped again before it had done the repeated request gave its client an error too, whatever the time of its return. The request is now repeated up to three times ([000-KRN-0486](000-KRN-0486-a-disk-whose-driver-died-in-a-write.md)). It was read in the code and is held by a host test. Three runs with stops 0 to 50 ms after a return did not meet it.

Whether 2 s is enough for a real USB stick, which its driver has to find again, is a question for KRN. No board was measured.

## Acceptance criteria

- [x] The boot disk's driver is stopped in the middle of its work on every kind of disk the tests can start from, on x86-64 and aarch64.
- [x] The program meets no error but after a late return, and no byte that is not its own; the volume is clean and every file whole on the host.
- [x] A stopped driver's memory comes back.
- [x] The mend in `vfs_server` (000-KRN-0486) is reviewed by KRN: accepted, 2026-12-31.
- [x] KRN's condition for the gate (`DRV/2026-12-31T1854Z-KRN-0486-repeats-accepted.md`): run at least 20 times on one machine in two lanes. 20 of 20 passed on LEG9 on 2026-12-31, x86-64, two at a time on four host CPUs (seeds 8001 to 8010 and 8101 to 8110): 100 disks, 1020 stops, no error, the longest return 1.1 s.
- [ ] The suite passes in the gate's groups "x86: files and block writes" and "aarch64: files and the block store".

## Not covered

A stop of `vfs_server` itself (its clients' open files end with it), the services of the network, of sound and of the cameras ([500-ASR-0020](500-ASR-0020-services-stopped-under-their-clients.md)), and a drive that finishes an old request after the next driver has started (000-DRV-0174, 0175 and 0180 hold that for the drivers' own tests).

## Related

Main task [500](500-fuzzing-abi-and-idl.md); [000-KRN-0079](../issues-done/000-KRN-0079-a-returning-drive-is-checked-to-be-the-same-medium.done) and [000-KRN-0085](000-KRN-0085-a-returned-device-reported-to-its-block-client.md) (the comparison of the medium); [205-KRN-0449](205-KRN-0449-an-nvme-restart-on-the-a733-keeps-the-ssd.md) (`nvme` started again); [351-ASR-0005](../issues-done/351-ASR-0005-power-loss-during-update.done) (power lost).
