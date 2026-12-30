# 205-DRV-0163 — `nvme` stops its controller before it is let master

**Type:** driver · **Owner:** `DRV` · **Priority:** P2 · **Status:** in work (2026-12-30) · **Blocked by:** — · **Roadmap:** H / 205 · **Constitution:** MC-6.3, MC-3.5

**Asked by:** KRN (2026-12-25), for [205-KRN-0449](205-KRN-0449-an-nvme-restart-on-the-a733-keeps-the-ssd.md), which has the shape and its reasons

## Problem

When `nvme` ends, init turns its controller's decode and bus mastering off. The controller stays enabled (CC.EN = 1). On the A733 the kernel does not let an enabled controller master, so the next `nvme` gets no device and the SSD is gone until the machine restarts. On other machines the next driver masters for a moment while the controller still holds the queues of the one that ended.

`nvme` also said nothing when a controller did not stop: the log had only `NO USABLE NAMESPACE`, as for every other failed start.

## Plan

1. **A last word `pci=<index>`** in the driver's arguments, the device's index as init knows it. Without it nothing changes. With it, once CC.EN is 0 and CSTS.RDY has gone to 0, and before AQA, ASQ and ACQ are written, the driver asks `mind::platform::resume(index)`. A refusal is logged and no disk is served.
2. **The word changes nothing else:** `guard::instance` and `guard::mode` leave it aside. A word that names no one device (no number, two words) leaves the controller untouched.
3. **A controller that does not stop** within CAP.TO gets a line of its own with CSTS, and no disk is served.

init's part (the registers lent alone, the word given) is KRN's, in 205-KRN-0449. This part works with today's init, which gives no such word.

## Acceptance criteria

- [ ] Host tests: the word is read, leaves the instance and the mode as they were, and a malformed one is refused.
- [ ] QEMU, today's init: the disk is served as before.
- [ ] QEMU, an init of the bench that lends the registers alone and gives the word: `nvme` serves its disk, also after `svc restart nvme`.
- [ ] The A733: with 205-KRN-0449, on its board run.

## Related

[205-KRN-0375](205-KRN-0375-the-a733s-pcie-configuration-reads.md), [205-DRV-0137](205-DRV-0137-nvme-read-only-by-inits-word.md).
