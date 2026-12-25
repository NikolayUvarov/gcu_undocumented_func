# 205-KRN-0449 — A restart of the A733's NVMe driver loses the SSD until the machine restarts

**Type:** kernel (aarch64), init · **Owner:** `KRN`; MOB / Codex may make it under KRN's review · **Priority:** P2 · **Status:** open (2026-12-25) · **Blocked by:** the board runs of [205-KRN-0375](205-KRN-0375-the-a733s-pcie-configuration-reads.md) · **Roadmap:** H / 205 · **Constitution:** MC-6.3, MC-3.5

**Found by:** KRN, reviewing 205-KRN-0375 (2026-12-16); numbered as agreed when that landed

## Problem

Read from the code, not run on the board:

- When `nvme` ends, init's quiesce turns the controller's decode and bus mastering off.
- The next grant wants the controller disabled (CC.EN = 0) before it lets it decode and master again. The driver that ended left CC.EN at 1.
- So the transition is refused, the controller's ready mark is cleared, and the SSD is gone until the machine restarts.
- It fails closed: nothing masters into memory that was given back. But a service that restarts is meant to get its device back (MC-6.3).

## Plan

1. Show it on the board: `svc restart nvme`, and the log of the refused grant.
2. Choose who disables the controller between the two drivers. KRN takes the shape. Either init writes CC.EN = 0 through its own mapping and waits for CSTS.RDY = 0 before the quiesce, or the kernel accepts a controller that cannot master, resets it and only then gives it out.
3. The memory the old driver lent for DMA goes back to the pool only once the controller has stopped, as today.

## Acceptance criteria

- [ ] On the A733, `nvme` restarted by `svc` and after a kill serves the SSD again, without a restart of the machine.
- [ ] A controller that does not stop in its time stays refused, and the log says so.
- [ ] No DMA memory of the old driver is given out before the controller stopped.

## Related

[205-KRN-0350](205-KRN-0350-the-a733s-nvme-started-read-only.md), [205-KRN-0375](205-KRN-0375-the-a733s-pcie-configuration-reads.md).
