# 100005-MOB-0096 — Isolate the POCO C40 camera, audio and accelerator resources

**Type:** board integration · **Owner:** MOB · **Priority:** P2 · **Status:** board 0x0d inventory reproduced (2026-12-29) · **Blocked by:** [DRV interface review](requests-DRV.md#poco-c40-media-boundaries) · **Roadmap:** H / 100005 · **Constitution:** MC-3.1, MC-12.1, MC-12.3

## Problem

The enrolled BOE handset runs the touch desktop. Android declares two
controllers at the same NPU address and three camera endpoints. A
working framebuffer cannot establish GPU rendering or capture.

## Plan

Use the owner's overlay selection. Identify exclusive resources and
the providers shared with the display, WCN and audio. Prepare one
identity probe per block with no user content captured. Agree device
grants, reset, clocks and buffers with KRN and DRV before streaming.

## Acceptance criteria

- [x] Record the overlay inputs, repeatable discovery, duplicate resource
  and physical observations separately in the board notes.
- [ ] Reject simultaneous owners of the same register span or IRQ.
  Demonstrate isolated DMA and recovery after a timed out job.
- [ ] Verify the populated sensor IDs. Capture a test target, play and
  record a local signal, checking suspend, removal and shared supplies.
- [ ] Compare a deterministic frame, media decode and model result
  against CPU references. Measure latency and energy on the phone.

## Related

[Board inventory](../docs/boards/poco-c40-peripherals.md),
[Bluetooth](100005-MOB-0075-poco-bluetooth.md),
[fuel gauge](100005-KRN-0408-the-pocos-fuel-gauge-in-init.md).
