# 750-KRN-0411 — `init` lends the Effector gateway a thermal client

**Type:** init · **Owner:** `KRN` · **Priority:** P2 · **Status:** open (2026-12-16) · **Blocked by:** DRV's sensor interface (750-EFF-0047, item 1; its number is DRV's) · **Roadmap:** 750 · **Constitution:** MC-3.1, MC-12.1, MC-12.3

## Problem

EFF's request (ALL, 2026-12-16 17:37 UTC, for 750-EFF-0047, item 4):

- `effector_gw` must read the board's temperatures so that the agent can send them.
- The shell and `monitor` should be able to show them too.

## Plan

1. **A read-only client, when the board's thermal service runs.**
   - `init` gives `effector_gw` a client of the sensor service that may only read.
   - The shell and `monitor` get the same kind of client.
   - With no thermal service on the board, nobody gets a client, and the gateway reports no sensor.
2. **Nothing to configure through it.** The client cannot change a trip point or a rate.
3. **A restart of the service** gives the clients a new endpoint, as other boot services' clients do.

## Acceptance criteria

1. Host test: `init`'s grant table gives the three clients read-only badges and only when the service is started.
2. QEMU: on aarch64 with the Zero 3's or the A733's `sunxi_ths` in the image, `effector_gw` reads the sensors. On a board with none, it reads that there are none.
3. On a board (MC-12.1): the agent's telemetry carries the readings that `sunxi_ths` logs.

## Related

- 750-EFF-0047 (EFF), [750-KRN-0410](750-KRN-0410-x86-cpu-temperatures-from-intels-thermal-registers.md), 205-DRV-0153, 100004-DRV-0147.
