# 178-DRV-0183 — A whole trained network runs on the A733's NPU

**Type:** driver (`a733_npu`), interface · **Owner:** `DRV` · **Priority:** P2 · **Status:** in progress (2026-12-31) · **Blocked by:** 178-DRV-0172 and 178-DRV-0173 (ready to land) · **Main task:** [178](178-models-on-every-accelerator.md) step 6 · **Roadmap:** A, H · **Constitution:** MC-1.5, MC-2.4, MC-12.1, MC-12.2, MC-12.4

## Problem

The A733's NPU has run single layers and jobs of up to four, with made-up weights ([178-DRV-0155](../issues-done/178-DRV-0155-the-a733s-npu-job-builder.done), [178-DRV-0172](../issues-done/178-DRV-0172-npu-wit-tensors-in-lent-memory.done)). No trained network has run on it, and none can through `npu.wit` 2.0. A small MobileNet needs, and the driver lacks:

- depthwise layers of stride 2 (Mesa's way, pooling by the first pixel, hung this core in boots 7 and 8 of 178-DRV-0154);
- up to 256 channels (64 now) and about 30 layers in one job (4 now);
- a weight scale for each output channel. The builder has only Mesa's requantization of a layer to one scale;
- memory for the activations used again by later layers: today each layer keeps an output of its own in the 1 MiB pool.

## The network

`person_detect.tflite` of [tflite-micro](https://github.com/tensorflow/tflite-micro) (Apache-2.0; commit `0afb6241d6e1e08e2f09efc4db2ba9eda538794c`, 300568 bytes, SHA-256 `808cfdfc0cf3a6fa6f6fa26bfa379ea97c16d5db7334637766e39c3408502e9d`): MobileNetV1 0.25 on 96×96×1, int8, trained on Visual Wake Words. Read from the file on 2026-12-31:

- 14 depthwise 3×3 layers (the first makes 8 channels of the one; five have stride 2) and 13 pointwise ones, up to 256 channels, ReLU6 as the clamp of an output scale of 6/255; then an average pooling, a 1×1 layer to two outputs and a softmax;
- weights symmetric int8 with a scale for each output channel. Within a layer the scales differ by a factor of 2 to 14, in the first two layers by 34 and 121.

## Plan

1. **Stride 2 of a depthwise layer: the core's own.** Mesa's merge request [!47528](https://gitlab.freedesktop.org/mesa/mesa/-/merge_requests/47528) (MIT, open, commit `69aed5970669`) reports the same hang on the T527 and replaces the pooling by one bit of the descriptor, for cores with `NN_NATIVE_STRIDE_TWO`; this core's row of the hardware database has it. The golden vectors are extended with it.
2. **The weights' scales.** Measured on the host first against TFLite's reference kernels: one scale a layer, several jobs a layer, a correction of the biases, 16-bit weights over 8-bit tensors. What the core takes of these is asked of the board by probes of one layer each.
3. **`npu.wit` 3.0** in place of 2.0: a job of up to 64 layers; each layer names where its tensors lie in the job's activation memory, so the client reuses it.
4. **The converter,** from the `.tflite` file to the job's layers and parameters, with the integer reference; the average pooling, the last layer and the softmax on the CPU.
5. **A client** (`tests/npu_stub`) runs the network on the board and compares every layer with the CPU's, with both times.

## Bounds, declared before the board runs it (2026-12-31)

- **NPU against the CPU's integer reference** (the core's arithmetic: one float scale, halves to even): every byte of every layer's output equal.
- **The reference against TFLite** (its reference kernels, the file's own per-channel weights), on the host, 202 images: the same class for at least 196, a mean difference of at most 4 steps of the last layer's output (127 steps are 1.59) and at most 25.
- The four ways of plan 2 were compared on the same 202 images, so they are not an untouched set; the way chosen (16-bit weights) has nothing tuned to them. Corrections of the biases were fitted on 100 others.
- For information, not a bound: the core's rounding alone, with TFLite's own weights, gives another class for 1 image of 302, and a mean difference of 1.3 steps.

## Acceptance criteria

- [ ] Host tests: the builder's descriptors and streams for the new shapes equal Mesa's byte for byte; the network converted, run on the model core and equal to the integer reference; the converter's refusals.
- [ ] `npu.wit` 3.0 replaces 2.0; the fuzz list, `docs/idl`, `docs/api` and `docs/profile` say what it is.
- [ ] On the A733: the network's every layer within the bounds above, its time on the NPU and on the CPU logged.
- [ ] The aarch64 build and the suites this touches.
- [ ] `hwdocs/vip9000nanodi.md`, `knowledge/09-npu-vivante-nn-jobs.md` and THIRD_PARTY.md.

## Related

[178-MOB-0024](178-MOB-0024-a733-npu-native-path.md), [178-DRV-0139](178-DRV-0139-the-a733s-viplite-npu-behind-178s-interface.md), [178-DRV-0154](../issues-done/178-DRV-0154-the-a733s-npu-service.done), [178-KRN-0341](178-KRN-0341-a733s-npu-memory-interrupt-and-dma.md), [178-KRN-0470](178-KRN-0470-nnd-is-the-npus-client.md)
