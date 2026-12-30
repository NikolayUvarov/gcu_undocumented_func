# 205-KRN-0375 — The A733's PCIe as the firmware left it: configuration reads checked, and the one NVMe on the kernel's PCI path

**Type:** kernel (aarch64), PCI · **Owner:** `KRN`; MOB / Codex may make it on its own branch under this number (delegated 2026-12-13), and KRN reviews it before its landing request · **Priority:** P1 · **Status:** in progress (2026-12-30: in `main` since e586c2da8, 2026-12-25; on the board an earlier build granted the idle SSD and took the firmware's memory back, 2026-12-16; run there from `main` on 2026-12-30; the check with the SSD removed is open) · **Blocked by:** [205-KRN-0376](205-KRN-0376-a-device-read-that-survives-an-abort.md) (the contained read) · **Roadmap:** H / [205](205-aarch64-boards.md) · **Constitution:** MC-1.5, MC-2.3, MC-3.1, MC-12.1, MC-12.3

## Problem

MOB's request of 2026-12-13 in `requests-KRN.md`, "A733 retained PCIe configuration access", for [205-PRT-0023](205-PRT-0023-a733s-pcie-host-after-the-firmware.md). MOB asked KRN to number it in `KRN/2026-12-13T0704Z-MOB-a733-v300-kernel-mapping.md` on `internal-dev-messages`.

- The A733's firmware brings up the PCIe link to the board's NVMe and leaves it so.
- MOB's handoff model checks the tuple and has host tests that include a lost link and a failed read at each step. It is at 7682f3551 on `codex/205-PRT-0023-a733-pcie-access`, in `fast-test` 0a568667b.
- At 7682f3551 the model performed no MMIO. In [trial 12](../docs/boards/orangepi4pro-a733-bringup.md#trial-12-on-the-board-and-return-to-ubuntu)
  the kernel candidate reached the controller, saw CC.EN set, kept the firmware
  ranges and refused the grant. KRN review of the ownership transition is pending.

- [Trial 13](../docs/boards/orangepi4pro-a733-bringup.md#trial-13-on-the-board-and-network-return-to-ubuntu)
  measured CC 0x460001 and CSTS 1 with mastering parked. Both enable
  and ready block the grant. The last link read succeeded.

## Plan

As MOB's request sets it out. No system-call change.

1. **On this board's tuple alone,** device-type reads through [205-KRN-0376](205-KRN-0376-a-device-read-that-survives-an-abort.md)'s contained read:
   - the DBI identification and bus registers at 0x06000000;
   - outbound regions 0 and 1 at 0x06300000;
   - the link status at 0x06400E0C.
2. **The first CFG0 page at 0x20000000,** read only after the exact mappings and the link check. No ECAM sweep.
3. **Conflicts refused:** any window that overlaps RAM, the firmware's ranges or another device.
4. **Only the validated 01:00.0 NVMe on the existing PCI path.** Before any grant:
   - the retained BAR and command are confirmed;
   - the BAR lies in outbound region 1's window. The firmware's BAR is the one used, not Linux's, which differs;
   - the issue answers DMA ownership, the cache policy for non-coherent DMA, and interrupts or polling.
5. **Untouched:** every link, PHY, power and iATU register.
6. **On failure:** an absent SSD, a failed read or a wrong tuple leaves the Live shell and the cable as they are, and starts no disk service.
   - QEMU and x86 are preserved.
   - [205-KRN-0350](205-KRN-0350-the-a733s-nvme-started-read-only.md) keeps init's default read-only policy. No write trial here.

## Conditions of the review (KRN, 2026-12-13)

1. **The CCU first:** before the first DBI read, the controller's bus gate and reset are read from the CCU (a plain read that cannot abort) and must show it clocked and out of reset. Otherwise there is one line and no read.
2. **Every controller and configuration read** goes through the contained read. A fault is one line naming the register, and the steps after it are skipped.
3. **Polling first.** No line or MSI is bound in this task.

## KRN's decision on the Command store (2026-12-16): accepted

The issue's first conditions allowed reads only. The branch adds one write: a 32-bit word to 0x20000004, the firmware's Command with bus mastering (bit 2) cleared and INTx disable (bit 10) set. The Status half is zero, which leaves its write-one-to-clear bits alone. It runs only after the whole chain of checks passed, and it is contained like the reads. KRN accepted it in `MOB/2026-12-16T0404Z-KRN-review-of-205-krn-0375-and-the-cc-en-question.md`: it stops the SSD's DMA before the kernel takes memory the firmware owned.

## Conditions before the landing request (KRN, 2026-12-16), as met on `claude/205-KRN-0375-a733-retained-pcie`

1. **Park before the pool takes memory: met by the second option.** After the park, the probe reads the firmware's ASQ and ACQ through the parked BAR. The grant stands only when both lie in boot-services memory (types 3 and 4) or were never set. Otherwise it is refused, and the line names both addresses and their memory types. Host test: `a733_pcie_keeps_the_grant_only_while_the_firmwares_queues_are_in_its_boot_services_memory`.
2. **The board tuple: met.** `board()` takes the Orange Pi 4 Pro's root alone, both strings exactly. When the CCU shows the host unclocked or in reset, or its link is down, nothing can master: the probe says so and the firmware's boot-services memory is taken. Host test: `a733_pcie_board_is_the_orange_pi_4_pros_root_alone_and_a_quiet_host_gives_memory_back`.
3. **The refusal line: met.** It names the read that faulted with its kind and ESR, apart from the last read that answered. A check that fails names the register and the value refused. A controller that is not idle after the park is named by its own line, after the CC and CSTS line.
4. **`idle()`: met.** It requires CC.EN and CC.SHN clear, CSTS.RDY and CFS clear, and SHST none or complete. NSSRO and PP are masked. Host cases accept CSTS 0x8, 0x10, 0x18 and 0x20 and refuse 0x2, 0x4, 0xC and 0x14.
5. **The budget's why: met.** It is one entry, 9868 → 9988 (120 lines), in a commit of its own, with a reason for each part: the containment, the tree binding, the NVMe status model. It was 8828 → 8948 on the first branch and 9002 → 9122 on the second, and is counted again on top of `main` 13f6ae31f.
6. **`docs/profile/bootstrap.md`: met.** It says that trials 12 and 13 read natively, and that the idle grant ran once, on 2026-12-16, on an earlier build.
7. **Merge main: met** at fc372e3b4. The text conflicts in 0350, 0375 and `issues/README.md` were resolved keeping both sides.

**The remaining limit** (KRN, `MOB/2026-12-16T1430Z-KRN-prt-0023-accepted-0375-conditions-met-merge-after-243.md`). The pool takes the firmware's conventional memory before the park. That memory is guarded by nothing beyond the firmware's own idleness. The real close of that window is the loader's stop of 205-PRT-0023. With another loader that leaves the controller enabled, the grant is refused and the boot-services memory is kept.

**A branch of its own, 2026-12-23** (KRN's review `MOB/2026-12-20T1525Z-KRN-NET-review-of-0341-part-b-and-0400.md`, 2.5). The change was also carried by 205-KRN-0400's branch; it left that branch, so that neither can be returned with the other. `claude/205-KRN-0375-retained-pcie-on-main` holds the net change of the reviewed 9da2cbf20..1c7fdccbf on `main` 7e106f7e1.

- The kernel's part is the reviewed text, unchanged. What moved is `init`'s: the block store's and the volumes' lists are `services::STORE_DRIVERS` and `services::VFS_DRIVERS` now, and both ask `may_lend`.
- **Which check keeps the boot-services memory** (asked again in that review): `board()`, the exact pair of the Orange Pi 4 Pro's root strings, selects this path. On it, the memory is taken when the park and the queues' check pass, or when `quiet()` shows a host that cannot master. Otherwise it is kept.
- **The log line of condition 1**, from the run below: `A733 PCIE: THE FIRMWARE'S ADMIN QUEUES 0x13C337000 AND 0x13C338000 LIE IN ITS BOOT-SERVICES MEMORY`.

**On `main` after 264-KRN-0358, 2026-12-24.** The request of 2026-12-23 was withdrawn so that 0358 could land first; both change the kernel's size budget. `main` 13f6ae31f is merged into the branch: ABI 55, handoff 56, with 0341's part B, 205-KRN-0400 and 000-KRN-0431. This change alters neither number.

- **Read for conflicts git does not show; none found.**
  - `NODE_UPDATE` refuses CCU +0x1380 to +0x138F on this board. The CCU registers `init` writes for the NPU, SDC1, the SD slot, the Ethernet and the thermal sensor are others.
  - `bind` refuses a tree in which another node's registers share a page with the PCIe ranges, so no node `init` lends is newly refused on it.
  - A fault of a contained access resumes before 000-KRN-0431's page-fault path, which handles programs' faults and not the kernel's.
  - The loader's kernel pages are `LOADER_CODE` now (205-PRT-0022). The identity-map check counts that type as RAM, as it did `LOADER_DATA`.
- **The board has not run this merge** (MC-12.1). Open there: the native NVMe read on this build, and a boot with the SSD removed.

The firmware's stop of the SSD before the handover, KRN's preferred answer to the CC.EN question, is 205-PRT-0023's: the loader on `claude/205-PRT-0023-a733-nvme-stop`. The follow-up KRN named, the NVMe's restart that loses the SSD until a reboot, gets its own number when this lands.

## Board run, 2026-12-16 (the first native read)

The bench `claude/205-PRT-0023-a733-nvme-bench` at e4b9c8fa0 combined this branch at fa2bf4225 with the loader's stop of 205-PRT-0023 and the shared window image. It was packaged without `--trial`; ISO sha 8f223abd… before seeding, 957f3873… after. One one-shot boot ran at 11:16:42 UTC from the cardless NVMe boot, under the maintainer's word to MOB of 2026-12-16. Firmware uImage `856589050d26`, launcher `585a56e49531`, `BOARD.DTB` `360316301b5a`.

```text
0.251 MIND CORE BOOT: NVME 00:03.0: SHUT DOWN (COMPLETE IN 26 MS) AND DISABLED IN 8 MS BEFORE THE HANDOVER: CC 0x0, CSTS 0x0
0.252 MIND CORE KERNEL: A733 PCIE 1F6D:ABCD LINK UP 01:00.0 ID 576510EC CLASS 010802 BAR 0x22100000 CMD 0x106
0.252 MIND CORE KERNEL: A733 PCIE VS 0x10400 CAP.LO 0xFF0103FF CC 0x0 CSTS 0x0
0.252 MIND CORE KERNEL: A733 PCIE: THE FIRMWARE'S ADMIN QUEUES 0x13C337000 AND 0x13C338000 LIE IN ITS BOOT-SERVICES MEMORY
0.252 MIND CORE KERNEL: FRAMES: 72800 KIB MORE FROM THE FIRMWARE'S BOOT-SERVICES MEMORY, 0 RANGES OF IT KEPT
0.512 [INIT] STARTED nvme PID=7
```

- The identification, the link and 01:00.0's class were read, and the NVMe was found on the PCI path. The controller was idle after the loader's stop.
- The firmware's admin queues lay in its boot-services memory (condition 1). The pool then took all of that memory: before, trials 12 to 15 kept its 40 ranges.
- The driver's read is recorded in 205-KRN-0350 and 205-PRT-0023.
- The board returned to Ubuntu over the effector485 cable. The original MIND image was restored and read back; the partition table and the EFI partition were unchanged.
- Not tested: a boot with the SSD removed (acceptance criterion 3), and an NVMe restart. The restart is the follow-up KRN named.

Evidence for this board and this build only (MC-12.1).

## Acceptance criteria

- [ ] Host tests of the model on both captured trees, as on MOB's branch, plus the CCU's check of condition 1.
- [ ] The QEMU suites unchanged on both architectures.
- [ ] On the A733, recorded with the firmware and build IDs:
  - the identification, the link and 01:00.0's class read;
  - the NVMe found on the PCI path;
  - with the SSD removed, the Live shell and the cable still work.

  Host tests are not evidence of the board (MC-12.1).

## Candidate for kernel review, 2026-12-13

The candidate includes 205-KRN-0376 at 87c8d589b. The EDK2 reference is
[SunxiPcieDxe](https://github.com/by-ai-for-ai/edk2-a733/blob/408c9cb091d0aa991b78a20cc8162b4ace385a4d/Platform/OrangePi/OrangePi4ProPkg/Drivers/SunxiPcieDxe/SunxiPcieDxe.c).
The [vendor CCU definitions](https://github.com/orangepi-xunlong/linux-orangepi/blob/3de7a14a69f9e1fcbfec914c972a5398f0abd6d9/bsp/drivers/clk/sunxi-ng/ccu-sun60iw2.c)
and the tree name the PCIe AUX and AXI clocks and two resets.

- The ARM64 kernel checks the identity map after installing the vectors.
  A RAM page anywhere in a containing 2 MiB block, firmware or reserved
  memory, a competing device page, ECAM or a coherent tree refuses the probe.
  The CCU's three registers are checked first. No PHY, power, clock, DBI,
  translation or BAR writes. The platform-node path cannot lend the PCIe
  ranges or change these clock registers.
- Only the fixed CFG0 Command low half changes, with zero in Status. A
  marked store has the same abort recovery and SError window as the load.
  The test kernel exercises the store at QEMU virt's unassigned page.
  A late asynchronous error outside that window remains a kernel fault.
- The kernel parks bus mastering, masks INTx and checks readback. It
  refuses live firmware queues (CC.EN or CSTS.RDY), fatal status and
  inaccessible registers. On a refused handoff the boot-services ranges
  remain outside the frame pool. An enabled controller needs a separate
  firmware shutdown agreement. No reset or media operation is attempted.
- Only 10ec:5765, class 010802 at 01:00.0, retained 16 KiB BAR0 at
  0x22100000, reaches the existing PCI grant path. Recheck the address and
  idle state before rearming DMA. No MSI or line. The existing driver
  polls and owns the queues in its private 128 KiB DMA region. On this
  noncoherent path the kernel cleans and invalidates before uncached
  mapping. This assumes identity DMA and makes no IOMMU isolation claim.
- Use the 205-KRN-0350 read-only default, with neither write word present.
  No client for VFS or blockstore. The board trial still needs a firmware
  ID, exact image ID, serial log, GPT header read comparison and an
  absent-device run. No change to the Linux installations or boot state.

## Retained status after trial 12 (2026-12-13)

The first refusal at CC.EN left CSTS unknown. Capture VS, CAP low, CC
and CSTS after the Command readback, with a final link check. A fault
or an inaccessible register stops the sequence. No new register write,
queue, or change to the DMA grant. The board still refuses an enabled
controller. A nonzero shutdown request or status also blocks the grant.
KRN and PRT review of the ownership transition is outstanding.

**Landed in round 258** (`main` e586c2da8828, 2026-12-25; gate `r258` of 71a9ab02d138, all 57 groups). It is the merge of `claude/205-KRN-0375-retained-pcie-on-main` (c75af0585) with the kernel's other tasks. **Left:** the runs on the A733. What a restart of the NVMe driver does to the SSD is [205-KRN-0449](205-KRN-0449-an-nvme-restart-on-the-a733-keeps-the-ssd.md).

**The A733 on `main`, 2026-12-30.** The round, its images and its limits: [the board's record](../docs/boards/orangepi4pro-a733-bringup.md#the-round-of-2026-12-30-main-on-the-board).

- On image M (bench tree `b8db2e7d1`: `main` 87ea347ca with 100005-DRV-0162 and 205-DRV-0163; manifest `0fb2ec6d4697b430`; the ring's SHA-256 `230dedbc994883842d8d0bf3266b7e232246bb09a78773f776657c4c0d9a4418`) the kernel logged `A733 PCIE 1F6D:ABCD LINK UP 01:00.0 ID 576510EC CLASS 010802`, the idle controller (`CC 0x0 CSTS 0x0`) and the firmware's two admin queues in boot-services memory. `nvme` found the controller on the PCI path and its namespace of 250069680 sectors, read-only by `init`'s word.
- It read sectors 0 to 2047 with SHA-256 `ac4598289bc367b13882e4f1b69c502c8c5a3368fb47ef1f4e7940ee7a76b597`, equal to Ubuntu's own read of the disk after the return. No write and no refused command.
- The criterion's first two points are met for this board and build. **Left:** the boot with the SSD removed, which needs the maintainer's hands.

## Related

- [205-PRT-0023](205-PRT-0023-a733s-pcie-host-after-the-firmware.md): the PCIe host after the firmware.
- [205-KRN-0350](205-KRN-0350-the-a733s-nvme-started-read-only.md): the NVMe started read-only.
- [205-KRN-0376](205-KRN-0376-a-device-read-that-survives-an-abort.md): the contained read.
