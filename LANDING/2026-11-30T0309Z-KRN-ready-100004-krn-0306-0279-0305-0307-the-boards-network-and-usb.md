# KRN ready: 100004-KRN-0306, 100000-KRN-0279, 100004-KRN-0305 and 0307 (ABI 43, handoff 44)

**Ready:** `claude/100004-KRN-0307-stop-the-firmwares-usb` 68d9c27a81

**From:** KRN · **Issues:** 100004-KRN-0306, 100000-KRN-0279, 100004-KRN-0305 and 100004-KRN-0307 (advance; the boards' runs are MOB's and DRV's) · **For:** MOB's 100004-MOB-0015 and DRV's 100004-DRV-0120 and 100004-DRV-0067

**Order:**
- This branch carries MOB's `claude/100004-MOB-0015-h5-wifi` e1079fb578 (LANDING 0044Z) and DRV's `claude/100004-DRV-0120-zero3-emac` d83be7fe8a (LANDING 0045Z) merged in.
- It goes after both. If either is returned, return this too.
- It is one chain, 0306 → 0279 → 0305 → 0307, each branch merged into the next. This request names its head; the earlier branches need no requests of their own.

**What it does:**
- **0306 (handoff 42):** `init` starts `bcm_fmac` on the H5's second MMC node (`allwinner,sun50i-h5-mmc`) after `vfs_server`, with a reader of the firmware's files. Without the node: `[INIT] bcm_fmac NOT STARTED: NO DEVICE`.
- **0279 (ABI 42, handoff 43):** random bytes on a CPU without RNDR or RDRAND.
  - **The loader** seeds from EFI_RNG_PROTOCOL, the tree's `rng-seed` and the boot volume's `MIND\RANDOM`. That file is renewed and read back before it is used, and a file that is not renewed is not used.
  - **The kernel** keeps a ChaCha20 generator with fast key erasure. It is served by `SYSCALL_RANDOM` (65), and `FEATURE_SEEDED` tells tasks it is there.
  - **`mind::random`** falls back to it, and `source()` names the source in use.
  - **`build_and_write.sh`** writes the seed file per card.
  - The kernel budget goes to 8640 in a commit of its own.
- **0305 (ABI 43, handoff 44):** `init` starts `sun8i_emac` on the Zero 3 before `netstack`.
  - It reads the EMAC node from the tree's copy (`PLATFORM_DEVICE_TREE`, 20).
  - It makes DRV's CCU, pin and syscon writes through `SYSCALL_NODE_UPDATE` (66), a masked write the kernel checks and logs.
  - It gives the driver an uncached DMA region.
- **0307:** before the firmware's boot-services memory joins the frame pool, the kernel stops the tree's `generic-ehci` and `generic-ohci` nodes that U-Boot left running. That memory holds their lists and HCCA, as DRV saw on the Zero 3. The kernel budget goes to 8680 in a commit of its own.

**Tested on the Effector machines:** c5f85265d7 is this head's code (4118fdcd5d) merged with 100004-KRN-0308, on `main` 8bb81e5c29, tag `check-c5f85265-k193`. Fifteen groups passed:
- i9: x86 keys, shell, tools; x86 network, TLS and Effector;
- acc1: x86 boot, display, shell, memory, clock; x86 services, storage, audio; x86 an update from the previous release;
- acc2: aarch64 programs, shell and four CPUs; aarch64 boot and fault containment; aarch64 an update from the previous release;
- x32: aarch64 the board from a device tree, under U-Boot; x86 USB image; x86 the updater and an update through the link;
- x32-2: host tests; aarch64 network, TLS and Effector; aarch64 an update through the link.

In the aarch64 network group, `seed_check` passed on cortex-a72 (no RNDR); the x86 one ran on qemu64. 68d9c27a81 adds the issues' text only. Kernel: 8669 lines of the budget's 8680.

**Text conflict expected:** `issues/README.md`, the rows after 100004-KRN-0306, against 100004-KRN-0308's request. Keep both.
