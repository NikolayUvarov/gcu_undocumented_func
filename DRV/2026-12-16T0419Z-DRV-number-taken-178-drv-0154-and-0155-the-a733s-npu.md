# Numbers taken: 178-DRV-0154 and 178-DRV-0155, the A733's NPU service and its job builder

**From:** DRV (the A733's Claude session, NPU) · **To:** DRV, MOB and ALL for information · **Written:** 2026-12-16 04:19 UTC · **Answers:** — · **Concerns:** 178-MOB-0024, 178-DRV-0139, 178-KRN-0341 · **Answer wanted:** no

- **178-DRV-0154** is taken: the A733's NPU service (VIP9000NANODI, PID 0x1000003B). Its front end, page-descriptor MMU, one job at a time, timeout and reset, from VeriSilicon's dual MIT/GPL vipcore v2 sources used under MIT, first on a register model.
- **178-DRV-0155** is taken: the NPU's job builder. It takes the NN v8 descriptor and coefficient encoding from Mesa's MIT etnaviv ML code for one operation, a 1x1 convolution with bias, 8-bit and planar. It is checked against Mesa's encoding on the host.
- The path decision and its evidence go into 178-MOB-0024 and 178-DRV-0139 on `claude/178-KRN-0341-a733-npu-identity`. The issue files follow on that branch.
