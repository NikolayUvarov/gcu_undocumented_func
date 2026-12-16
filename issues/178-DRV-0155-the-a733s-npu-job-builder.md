# 178-DRV-0155 — the A733's NPU job builder: Mesa's NN v8 encoding for a 1x1 convolution

**Type:** driver (the service's job generation) · **Owner:** `DRV` (the A733's Claude session) · **Priority:** P1 · **Status:** open (2026-12-16) · **Blocked by:** — for the host part; [178-DRV-0154](178-DRV-0154-the-a733s-npu-service.md) for the board · **Main task:** [178](178-models-on-every-accelerator.md) step 6 · **Roadmap:** A, G, H · **Constitution:** MC-5.1, MC-12.1, MC-12.2, MC-12.3

## Problem

The vendor's NBG 0x00020000 has no loader MIND may carry ([178-MOB-0024](178-MOB-0024-a733-npu-native-path.md#path-decision-2026-12-16)), so the service builds its own jobs.

Mesa's etnaviv ML code is MIT-licensed and gives the NN v8 descriptor (`etnaviv_ml_nn.c`) and the coefficient encoding (`etnaviv_ml_nn_v8.c`). It is pinned at Mesa main `5ebfd870b9c3fd5b1abe573ad9e7e99df1d08346`.

- **This core is in Mesa's tables but untested.** Mesa's hwdb has its row (`vip9000nano-di+`, customer 0x1000003b), but nobody has run Mesa on it.
- **The same format runs elsewhere.** The format is shown on the T527's VIP9000 core.
- **This core differs.** It has no TP engine, and it has features the T527's lacks.

## Plan

1. **Port the subset for one operation.** That operation is a 1x1 convolution with bias, per-tensor 8-bit quantization, and planar (NCHW) tensors, so no TP transpose is needed. Attribute the port in THIRD_PARTY.md under MIT.
2. **The description the service accepts.** It is checked before anything is built: operation, shapes, scales and zero points, weights, buffer handles and sizes. Anything else is refused with the reason, and the client chooses the CPU.
3. **Host tests:**
   - the encoded descriptor and coefficient bytes equal Mesa's for the same inputs, computed with Mesa's code on the host and stored as vectors;
   - an integer reference of the quantized convolution;
   - refusals for shapes, types and sizes out of range.
4. **The first job's predeclared check** ([178-MOB-0024](178-MOB-0024-a733-npu-native-path.md)):
   - the affine transform of 1024 points as a 3x32x32 planar tensor;
   - the tolerance derived before the run (178-MOB-0024): within one output step (0.0235) of the exact integer simulation, and within 0.039 of float64, where the simulated 8-bit error is 0.0147;
   - a float64 reference, all outputs finite;
   - graph, input and output hashes frozen.

   This test is not the FP16 criterion, which stays open.

## Acceptance criteria

- [ ] The host tests above pass. The aarch64 build passes.
- [ ] On the board (MC-12.1), through 178-DRV-0154: the first job's outputs are within the predeclared tolerance, timed against the CPU on the same input. A CPU fallback cannot pass it.
- [ ] Unknowns are recorded as found: the NN descriptor on this core, and the absence of TP.

## Related

[178-DRV-0139](178-DRV-0139-the-a733s-viplite-npu-behind-178s-interface.md), [178-DRV-0154](178-DRV-0154-the-a733s-npu-service.md), [178-MOB-0024](178-MOB-0024-a733-npu-native-path.md).
