# H5 display service restart audit, 2026-12-08

**Configuration:** Orange Pi Zero Plus2 H5, 2560x1440, confirmed release 202612071704, source 541283cda21d62c8916b71ef6b3f87907e1982af; owner serial cable at 115200.

## Finding — the restarted display cannot adopt the active flip buffer

**Assessment:** confirmed on this replacement; P2; KRN lifecycle/platform boundary with DRV; MC-6.1, MC-12.1, MC-12.3.

After `mindlink COM16 replace sunxi_display <ELF>`, init stopped PID 36 and started PID 65. The new driver refused an active scan-out at 0x40230000 because no `fb=` argument was present while the active address belonged to its retained DMA region; it did not know the original GOP address for recovery. The compositor stopped using the former driver's flip service. This is a refused restart, not successful low-CPU rendering. The ELF (f4eb2ac8e, SHA-256 8754a686e5f78e04ce25bbd766dd09ce448c8ece4bd07501c7385d3db8c45c39) passed 43 focused host cases before use.

The session restored the boot image and restarted only this test board. Its original release resumed 2560x1440 scan-out, accepted both compositor buffers, and logged 3370 accepted flips with no reported misses in the first minute. This does not certify the absence of the previously reported physical tearing.

## Evidence and scope

The old driver made 4,600,412 syscalls during a roughly 20-second baseline. A later 20-second zero delta belonged to the refused replacement and must not be compared as a performance result. Raw serial snapshots and ps/ping captures remain in the private board archive.

Source follow-up on the exact source identifies an unauthorized early read: `init::boot()` calls `framebuffer_at()` before it holds Observe/Control; `spawn_init` supplies Platform/Spawn and the service endpoint only, and `scheduler::control` requires Observe/Control for STAT. The helper ignores `STAT_PHYSMAP`'s failure and caches zero. Consequently `fb=` is absent from the saved spawn plan. The retained DMA address does match (`flip::adopt`: `(None, Some(buffer))`); the refusal text misleadingly describes it as neither address matching. No unsafe MMIO workaround or guessed framebuffer address was applied.

## Requested work

[The KRN request](../issues/requests-KRN.md#h5-display-restart-cannot-recover-its-scan-out-drv-2026-12-08) asks for physical-address, retained-DMA and scan-out recovery checks. DRV's complete-slot test remains in [100004-DRV-0125](../issues/100004-DRV-0125-a-tear-free-screen-on-the-h5.md).
