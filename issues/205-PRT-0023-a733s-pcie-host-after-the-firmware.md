# 205-PRT-0023 — A733's PCIe host after the firmware: MIND's own configuration access to the NVMe

**Type:** board, PCIe host · **Owner:** `PRT`; MOB / Codex may make it on its own branch under this number · **Priority:** P2 · **Status:** in progress (2026-12-16: the loader stops the SSD before the handover; the board's first native read-only read matched Linux; PRT's review and the write criterion are pending) · **Blocked by:** KRN and PRT handoff review, [init mode](205-KRN-0350-the-a733s-nvme-started-read-only.md) and [205-KRN-0375](205-KRN-0375-the-a733s-pcie-configuration-reads.md), waiting on [205-KRN-0376](205-KRN-0376-a-device-read-that-survives-an-abort.md) · **Roadmap:** H / [205](205-aarch64-boards.md) · **Constitution:** MC-1.5, MC-12.1, MC-12.3

## Problem

MOB's request of 2026-12-10 ("A733 native PCIe host after firmware exit"), for [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md).

- Vendor Linux drives `sunxi-pcie-v300-rc` at 0x06000000. A bounded Gen1 retry exposes the Realtek 10ec:5765 NVMe.
- Linux's NVMe root and the EFI probe's reads and writes work. Trial 12 read the endpoint configuration after firmware exit. Native disk I/O is pending.

## Board result, 2026-12-13

[Trial 12](../docs/boards/orangepi4pro-a733-bringup.md#trial-12-on-the-board-and-return-to-ubuntu)
read the retained BAR at 0x22100000. CC at BAR+0x14 was 0x460001.
The kernel refused to grant the device. The Live cable and desktop worked
and Ubuntu returned. Review a bounded controller handoff with KRN before
enabling native access. No storage acceptance criterion is complete.

[Trial 13](../docs/boards/orangepi4pro-a733-bringup.md#trial-13-on-the-board-and-network-return-to-ubuntu)
confirmed the enabled controller was also ready, without changing its
queues. [Trial 15](../docs/boards/orangepi4pro-a733-bringup.md#trial-15-with-the-long-running-effector-allowance)
again measured CC 0x460001 and CSTS 1. KRN and PRT review of the
handoff remains open. The controller grant was withheld in both runs.

## The loader stops the SSD before the handover, 2026-12-16

KRN answered the CC.EN question on 2026-12-16 (`MOB/2026-12-16T0404Z-KRN-review-of-205-krn-0375-and-the-cc-en-question.md` on `internal-dev-messages`). The kernel does not clear CC.EN; the preferred stop is the firmware's, before it hands over. On `claude/205-PRT-0023-a733-nvme-stop` that step is MIND's own aarch64 loader, the last EFI program before ExitBootServices. It lives on MIND's volume, so the A733's EFI partition is not changed.
- After its last read of the disk, the loader finds each PCI function of class 01:08:02 through EFI_PCI_IO.
- An enabled controller gets CC.SHN normal until CSTS.SHST is complete, then CC.EN and CC.SHN cleared until CSTS.RDY is 0, each within CAP.TO. A controller that is idle, unreadable or fatal is not written.
- One line each goes into the kernel's log.

**Tests:**
- `tests/nvme_stop_host.rs`, 5 cases: the sequence's two writes; idle, unreadable and fatal controllers left alone; each wait bounded by CAP.TO (TO = 0 counts as one unit); a failed read stopping the sequence.
- The aarch64 NVMe boot suite of `tests/qemu_smoke.py` now asserts the loader's line. It passed: `BOOT: NVME 00:04.0: SHUT DOWN (COMPLETE IN 0 MS) AND DISABLED IN 0 MS BEFORE THE HANDOVER`.
- A separate QEMU 8.2.2 run had an emulated NVMe holding the unseeded bench ISO, no network card and no owner identity. QEMU's own trace recorded `pci_nvme_mmio_shutdown_set`, then `shutdown_cleared` and `stopped` at the handover, then MIND's driver enabling the controller again and identifying it.

**On the board** (the bench `claude/205-PRT-0023-a733-nvme-bench` at e4b9c8fa0, 2026-12-16 11:16 UTC, under the maintainer's word to MOB):

```text
0.251 MIND CORE BOOT: NVME 00:03.0: SHUT DOWN (COMPLETE IN 26 MS) AND DISABLED IN 8 MS BEFORE THE HANDOVER: CC 0x0, CSTS 0x0
0.252 MIND CORE KERNEL: A733 PCIE VS 0x10400 CAP.LO 0xFF0103FF CC 0x0 CSTS 0x0
0.579 [NVME] CONTROLLER: VENDOR 10EC, MODEL HYV128X3(XT), FIRMWARE VC400618
0.659 [NVME] NAMESPACE 1: 250069680 SECTORS, WRITE CACHE, READ-ONLY
0.748 [NVME] SECTORS 0 TO 2047 READ: SHA-256 ac4598289bc367b13882e4f1b69c502c8c5a3368fb47ef1f4e7940ee7a76b597
```

- **The first acceptance criterion is met on this board and build:** the NVMe was enumerated by MIND, and its identity and capacity were logged. They match Linux's (HYV128X3(XT), VC400618, 250069680 sectors).
- **Sectors 0–2047 equal Linux's** fresh reference (`ac459828…`). Partition 1's first MiB is equal too, apart from the FAT32 state byte that Linux sets while the volume is mounted (205-KRN-0350).
- **No write:** the read-only word's guard admits only Identify, the queues' bring-up and Read. The partition table and the EFI partition were unchanged after the run.
- **The write, flush and restart criterion stays open.** It needs a bounded MIND-only region and the maintainer's word; none is asked here.

## Plan

1. **The host's windows and setup:** config/iATU windows and bus ranges, reset/power/PHY and the Gen1 sequence, interrupts or MSI, DMA width and cache ownership.
   - The vendor's configuration aperture is not called ECAM until its semantics are shown.
2. **Enumeration** through the kernel's PCI path. A grant for the host is a KRN task if one is needed.
3. **The NVMe:**
   - read first, verified;
   - then write, flush and restart in a bounded MIND test region only;
   - Ubuntu and the partition table preserved.
4. MOB / Codex may make it on its branch citing this task; PRT reviews and lands it.

## Acceptance criteria

- [ ] On the board: the NVMe enumerated by MIND, its identity and capacity logged.
- [ ] A verified read, then a bounded write, flush and restart. Recorded with the firmware and build IDs.
- [ ] QEMU suites unchanged.

## Handoff model and Linux reference, 2026-12-13

The initial driver argument landed in [205-DRV-0137](../issues-done/205-DRV-0137-nvme-read-only-by-inits-word.done).
The init policy is in 205-KRN-0350. The original model in
`common/a733_pcie.rs` qualifies the board's v300 binding. At 7682f3551 it had no live caller. It assumes the retained DXE mapping, with a fixed CFG0 target of
01:00.0 and noncoherent DMA. The reference SunxiPcieDxe.c has SHA-256
`0ef01dadce40596e669feb6c15a0df94cf110fab2ef237a08eb5a65e731891a9`.
DBI is at 0x06000000, outbound region 0 maps 16 MiB at 0x20000000 to
CFG0 for 01:00.0. Region 1 maps 96 MiB at 0x22000000 to PCI memory.
The read model requires a 64-bit BAR0 at 0x22100000. It cannot change
link training, issue any write, or infer ECAM from the aperture size.

Ubuntu's fresh warm boot via microSD after the Live run found 1f6d:abcd
and 10ec:5765, class 010802. The speed change timed out before Gen1 x1
and seven queues came up. Linux relocated the 16 KiB BAR to 0x22200000.
The disk had 250069680 sectors of 512 bytes. SHA-256 of LBA 1 was
`c8af23ee077e82e968cf193435a30b3d8ae0ededef37665936903ebc9c120941`.
This is a read reference for the same GPT. Linux's resources do not
establish the post-UEFI register contents or any MIND block transfer.

[205-KRN-0375](205-KRN-0375-the-a733s-pcie-configuration-reads.md) now
connects the model to the kernel on its review branch. The native handoff
and the LBA comparison are pending. No test write to the Ubuntu
partitions, the boot files or the GPT is permitted.

## Related

- [205-KRN-0344](205-KRN-0344-a733s-sd-controller-in-init.md), [205-PRT-0021](205-PRT-0021-orange-pi-4-pro-the-boot-contract.md).
