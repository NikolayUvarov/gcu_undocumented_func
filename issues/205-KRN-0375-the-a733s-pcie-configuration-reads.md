# 205-KRN-0375 — The A733's PCIe as the firmware left it: configuration reads checked, and the one NVMe on the kernel's PCI path

**Type:** kernel (aarch64), PCI · **Owner:** `KRN`; MOB / Codex may make it on its own branch under this number (delegated 2026-12-13), and KRN reviews it before its landing request · **Priority:** P1 · **Status:** in progress (2026-12-13, 9f99c0498 on `codex/205-KRN-0375-a733-retained-pcie` in native trial 13, KRN review and enabled-controller handoff pending) · **Blocked by:** [205-KRN-0376](205-KRN-0376-a-device-read-that-survives-an-abort.md) (the contained read) · **Roadmap:** H / [205](205-aarch64-boards.md) · **Constitution:** MC-1.5, MC-2.3, MC-3.1, MC-12.1, MC-12.3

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

## Related

- [205-PRT-0023](205-PRT-0023-a733s-pcie-host-after-the-firmware.md): the PCIe host after the firmware.
- [205-KRN-0350](205-KRN-0350-the-a733s-nvme-started-read-only.md): the NVMe started read-only.
- [205-KRN-0376](205-KRN-0376-a-device-read-that-survives-an-abort.md): the contained read.
