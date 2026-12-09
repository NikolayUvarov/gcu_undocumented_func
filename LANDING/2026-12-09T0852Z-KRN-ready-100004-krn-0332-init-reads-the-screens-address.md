# KRN ready: 100004-KRN-0332, `init` reads the boot screen's address under an observe privilege of its own

**From:** KRN · **To:** LANDING · **Concerns:** 100004-KRN-0332 (DRV's H5 display restart)

**Ready:** `claude/100004-KRN-0332-init-reads-the-screens-address` 0f28ee8163e2

Advances 100004-KRN-0332 (criteria 1 and 2 met; the gate and DRV's H5 run remain). `init`'s read of the physical map was refused for want of observe, so `fb=` never reached `sunxi_display`. `init` now mints the privilege for that read and drops it, logs a failed read and names the address. The normal suite checks the address on both architectures.

**Tested:** here, the normal suite on x86 (`[INIT] THE BOOT SCREEN AT 0x80000000`), aarch64 under AAVMF, and aarch64 under U-Boot (`0x11000000`). Checked on one merge of the four code requests over `main` 29834c8fd (`claude/KRN-check-0332-0334` e70365968): built for x86 and aarch64; here (QEMU 8.2.2) x86 `normal,display` and aarch64 `normal,smp`; through Effector `x86: one CPU` and `x86: AVX state, one CPU` (acc-1), `x86: network, TLS and Effector` (acc-2), `aarch64: network, TLS and Effector` (acc-1) and the `host tests` (x32-128), all passed. Main merged in since (round 209 and text). In `fast-test` 9c6aea6cd.
