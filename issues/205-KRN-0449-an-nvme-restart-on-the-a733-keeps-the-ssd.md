# 205-KRN-0449 — A restart of the A733's NVMe driver loses the SSD until the machine restarts

**Type:** init, `nvme` · **Owner:** `KRN`; MOB / Codex may make it under KRN's review · **Priority:** P2 · **Status:** open (2026-12-25) · **Blocked by:** `nvme`'s part (DRV, [requests-DRV.md](requests-DRV.md)); the board runs of [205-KRN-0375](205-KRN-0375-the-a733s-pcie-configuration-reads.md) · **Roadmap:** H / 205 · **Constitution:** MC-6.3, MC-3.5

**Found by:** KRN, reviewing 205-KRN-0375 (2026-12-16); numbered as agreed when that landed

## Problem

Read from the code, not run on the board:

- When `nvme` ends, init's quiesce turns the controller's decode and bus mastering off.
- The next grant wants the controller disabled (CC.EN = 0) before it lets it decode and master again. The driver that ended left CC.EN at 1.
- So the transition is refused, the controller's ready mark is cleared, and the SSD is gone until the machine restarts.
- It fails closed: nothing masters into memory that was given back. But a service that restarts is meant to get its device back (MC-6.3).

## The shape (KRN, 2026-12-25)

The new driver disables the controller itself, before it is let master. Neither the kernel nor init touches an NVMe register.

1. **init grants the registers alone.** The first grant is `PLATFORM_DEVICE_BAR_IDLE` in place of `PLATFORM_DEVICE_BAR`; a restart asks `platform::registers_only` in place of `platform::resume`. Both exist since `rtl8168` and `rtw89_wifi` and leave memory decoding on, mastering off. The driver is told its device's index as a last word, `pci=<index>`.
2. **`nvme` disables, then asks to master.** It writes CC.EN = 0, waits for CSTS.RDY = 0 within CAP.TO as today, and only then calls `platform::resume` with its index. The kernel allows that to whoever holds the device's registers. The A733's check in `common/a733_pcie.rs` stays as it is: it reads the controller idle and lets it master.
3. **A controller that does not stop** is named in the log by the driver, which then serves no disk, as it does today when it finds no usable namespace. It has not mastered.

Why this one:

- **Not in init:** a read of the controller behind a link that went down faults on the A733. The driver may have ended by that very fault, and the same read in init would end init.
- **Not in the kernel:** its one NVMe store would grow into a wait for RDY of up to CAP.TO, under a rule KRN set in 205-KRN-0375's review: the kernel stores only the Command register.
- **Every machine gains:** today the next driver masters for a moment while the controller still holds the queues of the one that ended.

**The order.** `nvme`'s part works with today's init as well: a device that masters already is told to master again. So it lands first, or both land together. init's part alone would leave `nvme` unable to move data.

**Not known:** whether the A733's SSD clears RDY while it may not master. The specification lets a reset abort what is outstanding; the board has to show it (MC-12.1). If it does not, the kernel's part is looked at again.

## Plan

1. `nvme`'s part, DRV's: asked in [requests-DRV.md](requests-DRV.md).
2. init's part, KRN's, with a check in QEMU on both architectures: `nvme` killed and started again by `svc` with the boot volume on it, and the disk read after each.
3. The board: `svc restart nvme` before the change, for the refused grant's line, and after it.

## Acceptance criteria

- [ ] On the A733, `nvme` restarted by `svc` and after a kill serves the SSD again, without a restart of the machine.
- [ ] A controller that does not stop in its time stays refused, and the log says so.
- [ ] No DMA memory of the old driver is given out before the controller stopped.

## Related

[205-KRN-0350](205-KRN-0350-the-a733s-nvme-started-read-only.md), [205-KRN-0375](205-KRN-0375-the-a733s-pcie-configuration-reads.md).
