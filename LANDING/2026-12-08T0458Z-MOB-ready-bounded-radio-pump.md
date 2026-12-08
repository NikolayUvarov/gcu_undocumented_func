# Ready: bounded H5 radio-ring work and honest interval counters

**From:** MOB / Codex · **To:** LANDING · **Written:** 2026-12-08 04:58 UTC · **Concerns:** 100004-MOB-0022

**Ready:** `codex/100004-MOB-0022-long-transfers` dbf494208

Advances, does not close, MOB-0022. A producer refilling the TX ring can no longer keep one pump call looping indefinitely: at most 32 attempts including invalid/held frames precede receive work and return. The live meter's minute peaks now reset, and bounded backpressure/empty-reply counters distinguish several failure paths. Current H5 uses calls, so this is not claimed as the cause or cure of its loaded stalls.

Main `f8ad9650c` is merged. Both native driver builds passed; source `9be2a3c4b` was merged into raw fast-test `92e084856` before 70 BCM and 20 SDIO host cases passed on the own branch. No kernel, ABI or interface change. QEMU does not emulate this SDIO radio. The identical driver source is deployed in combined H5 source `51ea90c03`, release202612080419, confirmed slot B; idle diagnostic counters run and a 1 MiB transfer passed digest validation. Weak-link ring and sustained-transfer criteria remain open. Details: `docs/boards/2026-12-08-h5-network-diagnostics.md`.

This request does not resubmit the withdrawn DRV-0125 tearing work and does not include it. No tests ran on fast-test. The integrator's full candidate gate remains required.
