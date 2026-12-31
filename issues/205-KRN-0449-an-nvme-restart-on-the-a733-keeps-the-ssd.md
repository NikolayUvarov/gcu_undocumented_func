# 205-KRN-0449 — A restart of the A733's NVMe driver loses the SSD until the machine restarts

**Type:** init, `nvme` · **Owner:** `KRN`; MOB / Codex may make it under KRN's review · **Priority:** P2 · **Status:** in progress (2026-12-30): made and tested in QEMU, the A733's run is left · **Blocked by:** the A733's run (DRV or MOB) · **Roadmap:** H / 205 · **Constitution:** MC-6.3, MC-3.5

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

- [x] On the A733, `nvme` restarted by `svc` and after a kill serves the SSD again, without a restart of the machine (DRV's run below: read-only, no client of the disk).
- [ ] A controller that does not stop in its time stays refused, and the log says so.
- [ ] No DMA memory of the old driver is given out before the controller stopped.

## Progress (2026-12-30)

- **`nvme`'s part** is DRV's, [205-DRV-0163](205-DRV-0163-nvme-stops-its-controller-before-it-masters.md) (06d866f25). This branch, `claude/205-KRN-0449-nvme-gets-its-registers-alone`, stands on it.
- **init's part:** `nvme` and `nvme#1` get BAR 0 as `PLATFORM_DEVICE_BAR_IDLE`, their last word is `pci=<index>`, and a restart asks for the registers alone, as for the Realtek cards.
- **The check,** suite `nvmeagain` (QEMU 8.2.2, TCG, 4 CPUs, this session's container, a real FAT volume): passed on x86-64 and aarch64. `nvme` is restarted twice by `svc` and once by `init` after a kill, and a file of the boot volume is read and written after each. QEMU's trace gives the order at every start: mastering off, controller stopped, mastering on, ready.
- **It fails with the init before this change** (x86-64): the controller masters first and is stopped after that.
- **The firmware differs:** OVMF leaves the controller running with its own queues, AAVMF leaves it stopped. So the first start gains by the change as well.
- **On the A733** (DRV's run of 2026-12-30: Orange Pi 4 Pro, a Live image of 87ea347ca with 205-DRV-0163 and 1fac1a960, `nvme` read-only by init's word). After each start the next `nvme` named the controller and its namespace of 250069680 sectors and read the same four hashes: sectors 0 to 2047, equal to what Ubuntu reads of the same disk before and after, and the first 2048 sectors of its three partitions.

| Step | At | Sectors 0 to 2047 read |
|---|---|---|
| the first start | 0.518 s | 0.714 s |
| `svc restart nvme` | 1230.022 s | 1230.127 s |
| `svc restart nvme` | 1260.054 s | 1260.159 s |
| `kill` of its PID | 1290.075 s | 1290.184 s |

  With the init before this change, one `svc restart nvme` ends in `QUIESCE FAILED …; DMA RETAINED, NO RESTART`, as reported. So this SSD clears RDY while it may not master.
- **Not shown:** a disk with clients on the board (`vfs_server` and `blockstore` held no client of this `nvme`); a controller that does not stop, which neither QEMU's nor this SSD's was. `nvme` names it in the log and serves no disk; no run has seen that line.

**Landed in round 263** (`main` bbab095c0296, 2026-12-31). The suite `nvmeagain` passed there on x86-64.

## Related

[205-KRN-0350](205-KRN-0350-the-a733s-nvme-started-read-only.md), [205-KRN-0375](205-KRN-0375-the-a733s-pcie-configuration-reads.md).
