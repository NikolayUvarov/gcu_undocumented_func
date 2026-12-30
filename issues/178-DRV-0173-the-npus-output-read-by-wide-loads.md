# 178-DRV-0173 — The NPU's output is read out of its pool by wide loads

**Type:** performance (`a733_npu`) · **Owner:** `DRV` · **Priority:** P3 · **Status:** open (2026-12-30) · **Blocked by:** 178-DRV-0172, 205-DRV-0167 (both ready to land) · **Main task:** [178](178-models-on-every-accelerator.md) step 6 · **Roadmap:** A, H · **Constitution:** MC-4, MC-12.1

## Problem

A layer of 64×64 takes a client 6.2 ms on the A733, of which the core works 0.49 ms and `read` 5.4 ms ([178-DRV-0172](178-DRV-0172-npu-wit-tensors-in-lent-memory.md#the-board-images-af-and-ag-2026-12-30)): the pool is mapped uncached, and `memcpy` takes 256 KiB out of it by words of 8 bytes, each a bus access.

## Plan

- `read` copies through [`usb_host/src/words.rs`](../usb_host/src/words.rs) (205-DRV-0167): pairs of vector registers into a piece of cached memory, then into the client's. On this board 64 KiB took 0.36 to 0.50 ms that way, against 1.3 to 1.8 ms by words of 8 bytes. An offset that is not a multiple of 32 is brought to one by a first short copy.
- Not here: a pool the CPU maps cached, with the caches cleaned and dropped around a job. It would take the reading to about the speed of memory, needs a kernel interface for cache maintenance, and is worth asking for only if this does not do.

## Acceptance criteria

- [ ] Host tests: `read` gives the output's bytes from every offset around a boundary of 32 and at its end, and nothing past what was asked.
- [ ] On the A733: `tests/npu_stub`'s jobs exact, with `read`'s time beside the one above.
- [ ] The aarch64 build.

## Related

[178-DRV-0172](178-DRV-0172-npu-wit-tensors-in-lent-memory.md), 205-DRV-0167, [000-KRN-0469](000-KRN-0469-a-copy-from-off-a-words-boundary.md)
