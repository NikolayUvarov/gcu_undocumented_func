# Power lost during an update

**Version:** 1.0 (2026-12-31, [351-ASR-0005](../../issues-done/351-ASR-0005-power-loss-during-update.done)) · **Constitution:** [v1.6](../../constitution/EN/MIND_CORE_Constitution_v1.6.md) MC-9.3, MC-12.1, MC-12.2

MC-9.3 asks that an update interrupted at any point leave a system that boots. This page says how that is tested, at which moments, and what the tests do not show.

## How

QEMU writes every write and flush of the boot disk into a log, in order (its `blklogwrites` driver). The `powerloss` suite of `tests/qemu_smoke.py` records two updates in a row that way:
1. release 6 into the empty slot B, while release 5 runs from slot A;
2. release 7 into slot A, over release 5's files, while release 6 runs from slot B.

Each is the updater's own work from the cable's directory: staged, booted on trial, confirmed, the version floor raised. `tests/power_loss.py` then rebuilds what the disk could hold had the power gone at any moment:
- **a write before the last flush** is there;
- **a write after it** is there or not, each by itself, in any order, as a disk with a volatile write cache may leave it;
- **a sector** is written whole or not at all. A boot record is also tried cut at each of its bytes.

## What is checked for every moment

These hold for every moment and every order of the unflushed writes, since each version of each sector is looked at by itself:

| Statement | How it is checked |
|---|---|
| **The running slot stays whole.** No write puts another byte where its files, the loader at `EFI/BOOT/` or the way to the boot records need theirs | Every sector of every write is held against the bytes those files need: their data, their entries in both FATs, their directory entries, the boot sector |
| **The new slot is on the disk before it can be booted.** At the last flush before the trial's record, every file is there as the release's manifest lists it, and no later write touches one | The disk as of that flush is read, and each file's SHA-256 compared |
| **One boot record is in flight at a time** | A flush follows each record before the next is written |
| **Every state of the two records boots a slot that is whole.** The old one until the trial's record is there, the new one from then on | Each of the four writes (the trial, its count, the confirmation, the floor), cut at each of its 512 bytes, through the choice the bootloader makes (`plan` in `bootloader/src/slots.rs`) |

## The moments booted

The disk of each moment is rebuilt and booted in QEMU. Its first boot must start the slot named and reach the shell's prompt, and the machine, left alone, must finish: the new release confirmed, and each of its files as its manifest lists it.

`fsck.fat` may then find two things a cut leaves for good, and nothing else. The suite prints how many of each it found:
- **clusters taken with no file holding them.** They are lost room: a mount never gives them out, and a repair frees them;
- **entries of the second allocation table behind the first.** The file service writes the two copies one after the other, and a cut between them leaves the second as it was. MIND Core reads the first copy alone, so nothing reads the difference. 000-KRN-0474 brings the second copy up at the next mount; until it is in `main` the suite accepts the difference and counts it.

| Moment | Slot that boots |
|---|---|
| the first file being staged | the old one |
| a third of the release staged | the old one |
| the same, some writes since the last flush lost | the old one |
| everything staged, before the trial's record | the old one |
| the trial's record cut in the middle | the old one |
| the trial's record written, before the restart | the new one, on trial |
| the count of its try cut in the middle | the new one, on trial |
| the trial running, its try counted | the new one, on its next try |
| the confirmation cut in the middle | the new one, on its next try |
| the confirmation written | the new one |
| the floor's record cut in the middle | the new one |
| everything written | the new one |

The first update boots all twelve; the second the four that differ with a slot already full.

## Measured

2026-12-31, the tree of this page on `main` 61057e781a, QEMU 8.2.2 under TCG; x86_64 with 4 CPUs and OVMF, aarch64 (`virt`) with the suite's default and AAVMF; the boot disk's write cache as QEMU gives it, on:

| Boot disk | Update | Writes and flushes | Moments booted | Left on the volume |
|---|---|---|---|---|
| x86: AHCI | release 6 into the empty slot | 18 469 | 12 of 12 | 2 clusters, after a cut in the first file |
| x86: AHCI | release 7 over release 5 | 1681 | 4 of 4 | nothing |
| x86: NVMe | release 6 into the empty slot | 18 415 | 12 of 12 | 2 clusters, after a cut in the first file |
| x86: NVMe | release 7 over release 5 | 1712 | 4 of 4 | nothing |
| aarch64: VirtIO | release 6 into the empty slot | 18 585 | 12 of 12 | 2 clusters, after a cut in the first file; 2 entries of the second table, after a third of the release |
| aarch64: VirtIO | release 7 over release 5 | 1690 | 4 of 4 | nothing |

Each update had 2052 states of the records. Where a third of the release falls differs from run to run: in earlier runs that cut left entries of the second table behind on AHCI (3) and NVMe (2) too, all of one file of the new slot.

## What the tests do not show

They are evidence for these configurations, not a proof (MC-12.1, MC-12.2).
- **Real media.** The disk is QEMU's. The rebuilt disks rest on two properties of it: a flush that was answered holds, and a sector is whole. A stick or a card that answers a flush early, or loses neighbours of what it was writing, is outside them. No machine has had its power cut for this test.
- **Other ways in.** The release comes from the cable's directory. One from the network, a mirror or the Effector server is staged by the same code, but no log of it was taken.
- **A machine at work.** Nothing but the system's own services writes during the update. A cut under a program's writes is the file service's matter.
- **A second cut.** Each rebuilt disk is booted once and left to finish. A second cut on the way is not tried.
- **The firmware's own store.** A machine's firmware keeps its variables in a flash of its own, whose writes no log here holds. The slot is chosen from the two records alone.
- **The bootloader's write on SATA.** OVMF sends an AHCI disk no flush after it, and an NVMe disk one ([knowledge/69](../../knowledge/69-the-disks-writes-logged-in-qemu.md)). So the power can take the count of a try with it: the trial then has one try more. The kernel flushes before the next record is written. What other firmware does is not known.
