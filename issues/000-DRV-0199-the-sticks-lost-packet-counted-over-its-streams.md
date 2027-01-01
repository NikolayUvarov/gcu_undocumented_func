# 000-DRV-0199 — The capture stick's check counts its packet to lose over all of its streams

**Type:** defect (a test) · **Owner:** `DRV` · **Priority:** P1 (it can fail the gate) · **Status:** in progress (2026-12-31) · **Blocked by:** — · **Roadmap:** 158, 205 · **Constitution:** MC-12.1, MC-12.2

## Problem

`capture_stick_check` (205-DRV-0170, in the suite `usbaudio`) failed once in the gate of the round of 2027-01-01, on acc-1. `KRN` reported it (`DRV/2026-12-31T2039Z-KRN-the-capture-stick-check-in-the-gate.md` on `internal-dev-messages`).

The check has the emulated stick lose its 1200th packet and looks whether the left and right samples keep their places. The stick counted the packets of one stream. In that run the capture overflowed twice in its 3 s, and each time the stream began again and counted from 0. No stream reached the 1200th packet, so none was lost, and the check failed. The samples were whole.

The overflows mean that `usb_host` or `audio_gw` was late for the stream's packets. Which of them, the check did not say.

## Plan

1. The stick counts the packets since the test asked for the loss, whichever stream they belong to. It loses the next one that ends inside a frame, as the 1200th did.
2. A failure names who was late: the lines of `audio_gw` on its capture and those of `usb_host` on the streams that ended.
3. That an overflow happens at all on a machine with little load is not mended here. 000-KRN-0484, in the next round, lets a service that is ready run before another's slice of 10 ms ends. If the check still shows overflows after it, its failure text says where to look.

## Acceptance criteria

- [x] With a stick that breaks every stream after 0.8 s while a loss is awaited, the check of before fails as in the gate, twice of two, and this one passes, three times of three (LEG9 at a load of 9 to 12).
- [x] The suite `usbaudio` on x86-64 (LEG9).
- [ ] The suite `usbaudio` on aarch64.

**Seen on the way:** on LEG9 at a load of 45 the first capture, before any loss, failed once with two overflows. `audiostub duplex` then failed three times for too few frames played, with the old check as well. Both pass once the machine is quieter. So the suite still needs a machine that is not short of processors.

## Related

[205-DRV-0170](../issues-done/205-DRV-0170-a-microphone-beside-a-camera-on-ehci.done), [000-DRV-0188](../issues-done/000-DRV-0188-two-usb-checks-on-the-gates-machines.done).
