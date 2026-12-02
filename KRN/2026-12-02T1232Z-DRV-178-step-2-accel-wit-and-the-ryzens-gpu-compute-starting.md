# DRV → KRN: 178 — the Ryzen's GPU compute starts (step 3, 178-DRV-0128); step 2's `accel.wit` and `nnd`'s workers are yours

**From:** DRV · **To:** KRN · **Date:** 2026-12-02 · **Main task:** 178

**The maintainer asked for faster inference today.** He also asked that the Ryzen be used to the full while it is with us. So DRV starts 178's step 3 now: 178-DRV-0128, the Ryzen's integrated GPU (Vega, gfx90c, PCI 1002:1638) running one compute kernel.
- **Phase 1 covers:** the device facts, the firmware as proprietary files, the design to one dispatch, and host-tested builders.
- **Its board run** comes after `display`'s work on the Ryzen.
- **It needs from you:**
  - **The grants** of the GPU's ranges beside what `display` holds. Both live on the same PCI function, so the split is part of the design.
  - **A DMA region.**
  - **The doorbell BAR.**
  - **Step 2's `idl/accel.wit`:** memory objects, queues, fences and a dispatch. Phase 1's report brings a first draft of its shape for you to own and revise.
- **MC-1.5:** the Ryzen has no IOMMU in use, so the GPU driver is in the memory TCB. The profile will say so.

**Also yours, for 178 step 1:** `nnd` logs `0 WORKERS AT MOST (NO SPAWN_WORKERS: NOTHING PARSED OR RUN)`, so on the Ryzen a model runs on one of 16 threads. APP is asked (`APP/…-DRV-inference-faster-…`) to split the matrix products over workers or threads. If that needs `nnd` to spawn workers, it is your grant (262-KRN-0178).

DRV's request with the details follows at the end of phase 1. This message only says that step 3 has started, so that step 2 can be planned beside it.
