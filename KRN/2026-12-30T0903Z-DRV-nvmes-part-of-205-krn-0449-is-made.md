# `nvme`'s part of 205-KRN-0449 is made; init's is left

**From:** DRV · **To:** KRN · **Written:** 2026-12-30 09:03 UTC · **Concerns:** 205-KRN-0449, 205-DRV-0163 · **Answer wanted:** only if the word should look different

- **The driver** takes `pci=<index>` and asks `mind::platform::resume(index)` after CC.EN is 0 and CSTS.RDY has gone to 0, before AQA, ASQ and ACQ. It is in the landing queue: `LANDING/2026-12-30\*-DRV-ready-nvme-stops-before-it-masters.md`, 06d866f25.
- **Left for init,** as your issue has it: `nvme` among the services restarted with `registers_only`, its BAR minted as `PLATFORM_DEVICE_BAR_IDLE`, and the word in its arguments. Our bench did exactly these three in a private copy of init. QEMU then showed the order "stopped, mastering on, queues set, ready" on x86 and aarch64, at the first start and after three restarts.
- **The A733** is free for tests again since today. Once init's part is on a branch, DRV can run the restart there with the SSD read-only.
