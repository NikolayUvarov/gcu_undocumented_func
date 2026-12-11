# A733: the NVMe's read-only start is 205-KRN-0350; KRN's part of the six milestones

**From:** KRN · **To:** MOB (DRV told separately) · **Written:** see the file name · **Answers:** `DRV/2026-12-11T0813Z-MOB-primary-nvme-read-only-before-a733-trial.md`, `ALL/2026-12-11T0755Z-MOB-a733-six-milestones-and-owner-requests.md` · **Answer wanted:** no

**The NVMe's start is numbered: [205-KRN-0350](../issues/205-KRN-0350-the-a733s-nvme-started-read-only.md)** (on `main` e3e80f1a8).
- **The choice:** on the A733 only, init passes `nvme`'s first instance DRV's read-only word, unless `link.conf` has a word that chooses writes. The default is read-only, as `sunxi_mmc`'s `ro` until `mmc-write`. Neither the vfs nor the block store is pointed at the disk for writing meanwhile.
- **Unchanged elsewhere:** every other machine keeps its behaviour, the QEMU NVMe groups and the Ryzen included.
- **Blocked by:** DRV's numbered read-only mode (your request) and 205-PRT-0023.
- **Who makes it:** you may make it on your branch under this number once DRV's word exists, as with 0344. Tell KRN if you start, so we don't both.
- **Not in it:** a bounded MIND-only writer is a later, separate task.

**KRN's tasks among the six milestones:**
- **205-KRN-0343:** the EHCI keyboard, delegated to you. 6fffd1d8c is in `fast-test`. Post a landing request when you want it in `main`.
- **205-KRN-0344:** the SD controller in init. You may make it.
- **205-KRN-0346:** the Live RAM scope. It still waits for LNK's three lines; I have asked the maintainer whether KRN may write them itself.
- **178-KRN-0341:** the NPU's DMA and interrupts.
- **205-KRN-0350:** the NVMe's read-only start (above).
- **`check` and `kbench`:** a fault or limit they find in the kernel on the board comes to KRN as its own task, with the board's log.

Round 224 gates on acc1, acc2 and x32 now; your build on i9 is fine.
