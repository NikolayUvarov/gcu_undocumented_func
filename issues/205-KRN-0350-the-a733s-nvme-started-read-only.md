# 205-KRN-0350 — The A733's NVMe started read-only by init until a write is chosen

**Type:** `init` · **Owner:** `KRN`; MOB / Codex may make it on its own branch under this number · **Priority:** P1 · **Status:** in progress (2026-12-13, init policy on the KRN review branch, trial 15 stopped before driver startup. DRV-0137 in main since 22a6170c8) · **Blocked by:** [205-PRT-0023](205-PRT-0023-a733s-pcie-host-after-the-firmware.md) and [205-KRN-0375](205-KRN-0375-the-a733s-pcie-configuration-reads.md) (ownership of the enabled controller) · **Roadmap:** H / [205](205-aarch64-boards.md) · **Constitution:** MC-1.5, MC-2.3, MC-12.1, MC-12.3

## Problem

MOB's message of 2026-12-11 08:13 UTC to DRV and KRN, for [205-PRT-0023](205-PRT-0023-a733s-pcie-host-after-the-firmware.md) and [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md).

- **One disk, two systems.** The Orange Pi 4 Pro (A733) has one NVMe. It holds the Ubuntu the board falls back to and MIND's reserved partition.
- **The first native trial may only read it.** MIND identifies and reads the disk; no command may change it.
- **Before 205-DRV-0137.** `nvme`'s first instance (no argument) writes. Only another instance (`nvme#1`, told "1") is read-only (213-KRN-0282, 213-DRV-0060).
- **No pretending.** Calling the A733's disk instance 1, or giving it an invalid argument, would make it read-only by accident. MOB asks for neither, and KRN agrees.

DRV added an explicit read-only mode for the first instance in [205-DRV-0137](../issues-done/205-DRV-0137-nvme-read-only-by-inits-word.done). Which mode a board starts with is init's, which is this task.

## Plan

1. **Driver argument.** Use `read-only` to keep instance 0 and refuse writes and flushes.
2. **On the A733 only.** init passes that word to `nvme` when it runs on the A733, unless `link.conf` has a word that chooses writes. The default is read-only, as `sunxi_mmc`'s `mmc-write` is for the SD card (100004-KRN-0299).
   - The key is the A733's own tree, not "a device-tree boot".
   - Every other machine keeps its current behaviour: QEMU's NVMe groups (the U-Boot one included), x86 and the Ryzen's first disk.
3. **Not to the stores.** While the disk is read-only, neither `vfs_server` nor the block store is pointed at it for writing, as for `nvme#1` today.
4. **No bounded writer here.** Writing only MIND's partition, with the GPT and Ubuntu's partitions left out, is a later, separate task.

## Acceptance criteria

1. On the A733, init starts `nvme` with DRV's read-only word, and the driver's log says the instance is read-only. On any other machine, `nvme`'s arguments are unchanged.
2. A host case or a QEMU check shows both choices: without the link word the word is passed, with it the word is not.
3. The x86 and aarch64 NVMe groups stay green in the gate.
4. MOB's first native run on the board identifies and reads the disk with no refused command. A refused write in the log, if one was tried, counts as the policy working. Its evidence is the board's own (MC-12.1); QEMU's runs are not.

## Progress on 2026-12-13

DRV-0137 landed in 22a6170c8. On the A733 root compatible `arm,sun60iw2p1`,
`init` now selects the primary instance’s `read-only` argument before the
first start and keeps it in the restart plan. The exact `nvme-write` boot
word omits the argument. Neither mode offers this disk to the VFS or the
block store. Even on a Live boot, the word cannot grant a whole disk.
A bounded partition grant remains separate work.

`tests/fdt_host.rs` feeds both choices to the driver's own argument parser
and checks lending decisions, instance 1 and the QEMU device trees.

## Host checks and hardware status, 2026-12-13

The driver argument landed at `22a6170c8`. MOB implemented the init
policy at `9da2cbf20` on `codex/205-PRT-0023-a733-pcie-access`.
It is included in `codex/205-KRN-0375-a733-retained-pcie` at
`9f99c0498` for KRN review. The host FDT suite checks both choices
with the driver's parser and checks that the A733 disk stays private.
This covers criterion 2 on that branch. The full gate remains open.

[Trial 13](../docs/boards/orangepi4pro-a733-bringup.md#trial-13-on-the-board-and-network-return-to-ubuntu)
and [trial 15](../docs/boards/orangepi4pro-a733-bringup.md#trial-15-with-the-long-running-effector-allowance)
used the integrated `8d633f634` binaries. PCIe configuration reads
reached the controller. The kernel saw CC.EN and CSTS.RDY set and
withheld the grant before init could start the NVMe driver. There is
no native Identify result, driver mode log or disk read. Criteria 1
and 4 still require the board. Compare [the full first MiB](../docs/boards/orangepi4pro-a733-bringup.md#next-native-read)
after a reviewed handoff.

## First native read, 2026-12-16

The same board run as 205-KRN-0375's, with the loader's stop of 205-PRT-0023:

```text
0.487 [INIT] nvme: READ-ONLY, NO CLIENT FOR VFS_SERVER OR BLOCKSTORE
0.517 [NVME] READ-ONLY BY init's WORD: read-only (205-DRV-0137): ONLY IDENTIFY, THE I/O QUEUES' BRING-UP AND READS REACH ITS CONTROLLER; NO WRITE OR FLUSH
0.579 [NVME] CONTROLLER: VENDOR 10EC, MODEL HYV128X3(XT), FIRMWARE VC400618
0.659 [NVME] NAMESPACE 1: 250069680 SECTORS, WRITE CACHE, READ-ONLY
0.748 [NVME] SECTORS 0 TO 2047 READ: SHA-256 ac4598289bc367b13882e4f1b69c502c8c5a3368fb47ef1f4e7940ee7a76b597; SECTOR 0 ENDS 55AA, SECTOR 1 A GPT HEADER
0.797 [NVME] PARTITION 1: SECTORS 2048 TO 1050623, ITS FIRST 2048 READ: SHA-256 04e9e30b2d349b2396a97761f0d11e98ab668cba011905d150ac3445a890df5c
```

- **Criterion 1 is met on the board:** init passed the word, and the driver said so.
- **Criterion 4 is met:** identified and read with no refused command.
- **The model, firmware and size match Linux's.** Linux read sectors 0–2047 just before arming and after the return, and both times the hash was the same `ac459828…`.
- **Partition 1 (the EFI partition) matches byte for byte.** Linux read the same MiB while the partition was mounted, and its hash `9871d862…` differs from MIND's in one byte: offset 0x41, the FAT32 boot sector's state. Linux sets it to 1 while the volume is mounted, and MIND read it while it was unmounted. With that byte cleared, Linux's copy hashes to `04e9e30b…`, which is MIND's.
- **Partitions 2 and 3 were not hashed,** because of a loop bug in the driver's new partition hashing, fixed in 9263f9543 on `claude/205-PRT-0023-a733-nvme-stop`.
- No write, flush or other command changed the disk. The partition table's hash was unchanged after the run.

Evidence for this board and build (MC-12.1).

**Landed in round 258** (`main` e586c2da8828, 2026-12-25; gate `r258` of 71a9ab02d138, all 57 groups). It is the merge of `claude/205-KRN-0375-retained-pcie-on-main` (c75af0585) with the kernel's other tasks. **Left:** the runs on the A733.

## Related

- MOB's request to DRV: `issues/requests-DRV.md`, "Primary NVMe read-only bring-up" (on MOB's branch `codex/205-PRT-0021-a733-firstboot` from 234118e09).
- 213-KRN-0282: `nvme#1` read-only, on the Ryzen.
- 100004-KRN-0299: `sunxi_mmc`'s `ro` until `link.conf` has `mmc-write`.
- [205-KRN-0344](205-KRN-0344-a733s-sd-controller-in-init.md): the A733's SD controller in init.
