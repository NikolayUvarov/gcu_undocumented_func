# 205-KRN-0350 — The A733's NVMe started read-only by init until a write is chosen

**Type:** `init` · **Owner:** `KRN`; MOB / Codex may make it on its own branch under this number · **Priority:** P1 · **Status:** open (2026-12-11) · **Blocked by:** DRV's task for a read-only first instance of `nvme` (MOB's request "Primary NVMe read-only bring-up" in `requests-DRV.md`, not numbered yet); [205-PRT-0023](205-PRT-0023-a733s-pcie-host-after-the-firmware.md) (the NVMe reached at all) · **Roadmap:** H / [205](205-aarch64-boards.md) · **Constitution:** MC-1.5, MC-2.3, MC-12.1, MC-12.3

## Problem

MOB's message of 2026-12-11 08:13 UTC to DRV and KRN, for [205-PRT-0023](205-PRT-0023-a733s-pcie-host-after-the-firmware.md) and [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md).

- **One disk, two systems.** The Orange Pi 4 Pro (A733) has one NVMe. It holds the Ubuntu the board falls back to and MIND's reserved partition.
- **The first native trial may only read it.** MIND identifies and reads the disk; no command may change it.
- **The driver cannot say so today.** `nvme`'s first instance (no argument) writes. Only another instance (`nvme#1`, told "1") is read-only (213-KRN-0282, 213-DRV-0060).
- **No pretending.** Calling the A733's disk instance 1, or giving it an invalid argument, would make it read-only by accident. MOB asks for neither, and KRN agrees.

DRV owns `nvme` and is asked for an explicit read-only mode of the first instance. Which mode a board starts with is init's, which is this task.

## Plan

1. **DRV's word first.** Wait for DRV's task to name how `nvme` is told "read-only" while it stays instance 0, for example an argument `ro`, as `sunxi_mmc` has.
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

## Related

- MOB's request to DRV: `issues/requests-DRV.md`, "Primary NVMe read-only bring-up" (on MOB's branch `codex/205-PRT-0021-a733-firstboot` from 234118e09).
- 213-KRN-0282: `nvme#1` read-only, on the Ryzen.
- 100004-KRN-0299: `sunxi_mmc`'s `ro` until `link.conf` has `mmc-write`.
- [205-KRN-0344](205-KRN-0344-a733s-sd-controller-in-init.md): the A733's SD controller in init.
