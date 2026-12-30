# 000-DRV-0174 — A disk's late answer is never taken for the next command's: `nvme`, `virtio_blk`, `ata`

**Type:** driver, defect · **Owner:** `DRV` · **Priority:** P1 · **Status:** in progress (2026-12-30: made and shown in QEMU; the full suites and a run on a real NVMe left) · **Blocked by:** — (it stands on [205-DRV-0163](205-DRV-0163-nvme-stops-its-controller-before-it-masters.md) and [205-KRN-0449](205-KRN-0449-an-nvme-restart-on-the-a733-keeps-the-ssd.md), which wait for landing) · **Roadmap:** B, H · **Constitution:** MC-6.1, MC-6.3, MC-12.1

Found while reading `nvme` for [307-DRV-0055](307-DRV-0055-what-a-flush-reaches-per-driver.md), whose record said that a flush answered late leaves the queue out of step.

## Problem

A disk may answer a command after the driver has stopped waiting for it. The command was answered failed, which is right. But the device still held it, and the driver sent the next command as if nothing were pending:

| Driver | It waited for | What the late answer then did |
|---|---|---|
| `nvme` | about 2 s, any command | Its completion was at the place where the next command's was expected, and the command identifier was not compared. The next read was answered done with the data of the read before it, and so was **every read after that**, one behind for good. A write or a flush was answered done before it was |
| `ata` | 10 s | The drive still offered the late data (DRQ). A command written then has no defined result (ATA/ATAPI-6; QEMU ignores it), so the next read took the late data as its own |
| `virtio_blk` | 10 s | The used ring's index was compared with the count of requests answered. A late answer could be the next request's; two requests finished together passed the expected index, and **no request was answered again** until the service restarted |

`ahci` restarts its port after such a command (AHCI 6.2.2) and `sunxi_mmc` resets its controller, so neither is concerned. `usb_storage` gives a command 30 s and recovers the device before it tries again.

**Shown before the change** in QEMU 8.2.2 (x86, 4 CPUs, 2026-12-30): one disk's reads held back by QEMU's throttling, then let go; every sector holds its own number.

| Driver | Reads after the first that failed |
|---|---|
| `nvme` | 64 answered done: **63 held another sector's data**, 1 its own |
| `ata` | 64 answered done: 1 held another sector's data |
| `virtio_blk` | none in 180 s: 18 reads failed one after another |

## What was done

- **`nvme`:** the queue pair is a module of its own (`nvme/src/queue.rs`), which a host test drives.
  - Each command has an identifier of its own (0 to FFFEh in turn), and a completion with another one is refused.
  - The deadlines are `ahci`'s and `ata`'s (000-DRV-0064): 10 s for a command and 30 s for a flush, on the monotonic clock, polled for 2 ms before the first sleep.
  - A controller that says it has failed (CSTS.CFS), or whose registers read all ones, is not waited for.
  - After a command with no answer the controller is stopped (CC.EN 0, CSTS.RDY 0), which ends the command, and started again with its queues empty. The command stays answered failed; it is not sent again.
  - A controller that does not stop or start again is asked nothing more until the service starts again, and the log says so.
- **`virtio_blk`:** the device is reset and its queue made anew after a request with no answer, with the same rule for a device that does not start again.
- **`ata`:** after a request that ended without its end the channel gets a software reset (SRST, ATA/ATAPI-6 9.2) before the next command.
- **`ata`, started again (2026-12-31):** a driver that was killed, or that failed, while the drive was in the middle of a command left it busy or offering data. The next instance sent IDENTIFY to it, took its answer for no drive (`[ATA] NO DISK ON PRIMARY CHANNEL`), and so did every one after it: the system had lost the disk it runs from until a reboot. A drive found so is now reset first. `nvme` and `virtio_blk` reset their device at every start and were not concerned.

No interface, ABI or `init` change.

## Acceptance criteria

- [x] **Host models:** `tests/nvme_queue_host.rs` (7 cases) and `tests/ata_ahci_waits_host.rs` (a drive that offers its data late, by 1 ms to 50 s past the deadline). With the identifier's comparison or the reset taken out, they fail.
- [x] **QEMU, x86:** the `block` suite's `late_answer_check`: a read of each of the three disks held back for 14 s is answered failed, once, and the 64 reads done after it each hold the sectors asked for (`ata` 289 right in all, `virtio_blk` 299, `nvme` 476; none of another sector).
- [x] **QEMU, x86, the driver killed in the middle of a command:** the `block` suite's `killed_in_a_command_check`: the system runs from the disk, whose requests are held back as the system's log is saved, and its driver is killed, three times; each time the disk is found again and a file on it read. `ata`, `nvme` and `virtio_blk` pass (2 CPUs, 2026-12-31); with the `ata` before this change the first kill already loses the disk. On the host, `a_drive_left_in_the_middle_of_a_command_is_found`.
- [ ] The groups that use the three drivers, on both architectures, and all host tests.
- [x] **A real controller:** the A733's SSD (HYV128X3(XT)) read by this `nvme` as before. Bench image AM, 2026-12-30 19:02 UTC, `nvme.elf` of 63fa0a717 in a bench image of ABI 57, nothing written: the first MiB's SHA-256 ac459828… and partition 3's 66f1b942… are what Ubuntu's `dd iflag=direct` read just before the boot. The three partitions' MiB took 34, 25 and 35 ms to read and hash; with the driver before this change, in three boots of the same day, 48 to 49, 90 to 115 and 39 to 62 ms. The board's ring: `AM-1.txt`, SHA-256 ab36e8e5…. A late answer of a real disk has not been seen and is not shown here.

**Not covered:** `ahci` in this check. QEMU 8.2.2 itself ends with SIGSEGV when a port is stopped in the middle of a held-back READ DMA EXT, which is what the driver has to do ([knowledge](../knowledge/67-holding-back-a-disks-answers-in-qemu.md)).

## Related

[307-DRV-0055](307-DRV-0055-what-a-flush-reaches-per-driver.md), [000-DRV-0064](000-DRV-0064-ata-and-ahci-waits-with-a-deadline.md), [205-DRV-0163](205-DRV-0163-nvme-stops-its-controller-before-it-masters.md), [205-KRN-0449](205-KRN-0449-an-nvme-restart-on-the-a733-keeps-the-ssd.md).
