# 178-DRV-0172 — `npu.wit`: a client's tensors in lent memory

**Type:** feature (`idl/npu.wit`, `a733_npu`) · **Owner:** `DRV` with `KRN` (the accelerator contract, `init`'s pool) · **Priority:** P2 · **Status:** open (2026-12-30) · **Blocked by:** KRN's word on the contract · **Main task:** [178](178-models-on-every-accelerator.md) step 6 · **Roadmap:** A, G, H · **Constitution:** MC-2.4, MC-4, MC-12.4, MC-12.7

## Problem

The NPU runs a 64×64 layer of 32→64 channels exactly in 0.48 ms ([178-DRV-0155](178-DRV-0155-the-a733s-npu-job-builder.md#layers-of-real-size-2026-12-30)), and no client can ask it to:

- `idl/npu.wit` 1.0 carries the input and the output in messages: at most 8192 bytes a tensor, 12288 bytes of parameters, two layers of at most 16 channels. Such a layer reads 128 KiB and writes 256 KiB.
- `init`'s pool holds 64 KiB of a job. The layers above took 1 MiB.
- No program of ours uses the service: `init` mints no client's badge.

## Plan

- `npu.wit` 1.1: `load`, `submit` and `read` take their bytes from memory the client lends for the call, as `audio.wit` does. The service copies them into its pool, so the NPU never reaches a client's pages and a client cannot change a job that runs.
- Sizes and layers up to what the job builder takes (`Conv::check`), each checked before anything is built (MC-2.4). A job that needs more of the pool than there is is refused by name.
- KRN's part: the pool's size (0x10d000 ran on the board), who is the client, and the contract 178 gives every accelerator.
- First client: a test program that runs one layer through the interface and compares it with the CPU.

## Acceptance criteria

- [ ] Model tests: a client's layer of 64×64 through lent memory; lengths and offsets past the lent memory refused; a client that ends in the middle of a job leaves the service ready for the next.
- [ ] On the A733: a client program's layer of 64×64 exact, with the time from its call to its answer next to the job's own.
- [ ] The aarch64 build and the suites it touches.

## Related

[178-DRV-0154](178-DRV-0154-the-a733s-npu-service.md), [178-DRV-0155](178-DRV-0155-the-a733s-npu-job-builder.md), [178-MOB-0024](178-MOB-0024-a733-npu-native-path.md), 178-KRN-0341
