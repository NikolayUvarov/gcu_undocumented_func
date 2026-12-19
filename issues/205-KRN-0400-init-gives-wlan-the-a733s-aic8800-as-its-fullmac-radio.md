# 205-KRN-0400 — `init` gives `wlan` the A733's `aic8800` as its FullMAC radio

**Type:** init (aarch64) · **Owner:** `KRN`; MOB makes it, delegated (2026-12-16) · **Priority:** P2 · **Status:** open · **Blocked by:** 205-DRV-0141 (`aic8800` as a wlanfm 1.1 server; not in main) · **Roadmap:** H / [205](205-aarch64-boards.md) · **Constitution:** MC-2.3, MC-3.1, MC-12.1, MC-12.3

## Problem

MOB's request: `KRN/2026-12-16T1404Z-MOB-request-init-gives-wlan-aic8800-as-its-fullmac-radio.md`, for 205-DRV-0141.

- `aic8800` serves `idl/wlanfm.wit` 1.1 when it finds an endpoint in `SLOT_SERVICE`. Without one, it keeps its passive bench scans.
- That code is on `claude/205-DRV-0141-aic8800-wlanfm`, host-tested only.
- On the A733, `init` gives it no endpoint, and `wlan` does not take it as a radio.
- 100004-KRN-0318 did the same for the H5's `bcm_fmac`.

## Plan

KRN's decisions of 2026-12-16:

1. **The endpoint.** `aic8800` gets a server endpoint in `SLOT_SERVICE`, as `bcm_fmac` does. Its other grants stay as on the bench branch (205-KRN-0388/0389):
   - SDC1's page;
   - the `sunxi_i2c#1` client;
   - R_PIO's page;
   - the read-only firmware scope.
2. **The radio.**
   - `aic8800` joins `RADIOS`, before `wlansim`, and `FULLMAC_RADIOS`.
   - `wlan` is then started with `fullmac`.
   - wlanfm 1.1 keeps 1.0's calls, so `wlan` takes it unchanged.
3. **The order: by start order, not by waiting.**
   - Through `services::MOVED`, `sunxi_i2c#1` and `aic8800` start before `wlan` and after `vfs_server`.
   - `init`'s SDC1 set-up keeps its place before the privilege drop.
   - `wlan` gets no code that waits for a late radio.
   - A board where `aic8800` does not start (no card, a refused grant) starts `wlan` as today: with another radio, or not at all when there is none.
   - Nothing else moves, and other platforms' order is unchanged.
4. **A safe start** leaves `aic8800` out like the other radios: the firmware load is its risky step.
   - The left-out set is a bit mask (`SAFE_LEFT_OUT`, `radio_bits`).
   - If adding it needs the mask widened, tell KRN before widening it: that changes a recorded format.
5. **The stack.** The ELF's 512 KiB stack is within `STACK_MAX_BYTES`. Any change to `init`'s or the kernel's accounting it needs is part of this task. There is no ABI change.
6. **Landing.** It lands with 205-DRV-0141 or after it, since `aic8800` is not in main. KRN reviews the `init` diff before the landing request.

## Acceptance criteria

1. `services_host`, on the A733's service set: `aic8800` before `wlan`, after `vfs_server` and `sunxi_i2c#1`. The other platforms' order is unchanged.
2. `init` builds for both architectures. The QEMU suites pass with `wlan` still taking `wlansim` there.
3. On the A733 (MC-12.1): `wlan` started with `fullmac` over `aic8800`, then a scan through `wifi`.
   - The join is the maintainer's, with his own script.
   - Nothing is claimed until it is seen.

## Related

- 100004-KRN-0318 (the same for `bcm_fmac`).
- 205-DRV-0141.
- 205-KRN-0388 and 205-KRN-0389 (the radio's other grants).
- [205-KRN-0398](../issues-done/205-KRN-0398-a-nodes-line-above-spi-15-lent-on-aarch64.done) (the A733's interrupt lines above SPI 15, in `main` since round 246; SDC1's SPI 162 may be lent to `aic8800` through `PLATFORM_NODE_IRQ`, not yet shown on the board).
- NET's wlanfm 1.1 review: `ALL/2026-12-16T1400Z-MOB-aic8800-needs-the-same-wlanfm-1-1-host-supplicant.md`.
