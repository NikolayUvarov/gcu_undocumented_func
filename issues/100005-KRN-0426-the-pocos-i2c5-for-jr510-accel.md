# 100005-KRN-0426 — The POCO C40's DesignWare I2C5 lent to `jr510_accel` on its exact tuple

**Type:** `init`, `common/jr510_nodes.rs` · **Owner:** `KRN` (made by `MOB`, as [100005-KRN-0361](100005-KRN-0361-the-jr510s-devices-in-init.md) was; KRN reviews) · **Priority:** P2 · **Status:** open (2026-12-20) · **Blocked by:** — · **Roadmap:** H / 100005 · **Constitution:** MC-2.4, MC-3.1, MC-12.1, MC-12.4

**Asked by:** MOB, 2026-12-13, in `requests-KRN.md`, for [100005-MOB-0046](100005-MOB-0046-poco-c40-i2c5-accel-and-rotation.md) · **Recorded:** 2026-12-20, by the kernel session

## Problem

The POCO's U-Boot probe (run `20261213T181952Z-accel-probe`) found the accelerometer reachable AP-direct:
- DesignWare I2C5 at `0x34100000`, `IC_COMP_TYPE` `0x44570140`;
- clocks already open;
- the Silan SC7A20 answering, with no proprietary sensor hub.

`jr510_accel` needs that one page. MOB's branch `codex/100005-MOB-0069-poco-glink` already carries the binding and the image, and `fast-test` holds `jr510_accel` at handoff 57.

## Plan

- **The page and nothing else.** Lend only the 4 KiB page `reg = <0 0x34100000 0 0x1000>`, `compatible = "snps,designware-i2c"`, `status = "okay"`, on the POCO's exact tuple (`xiaomi,frost` `jlq,jr510`), in `SLOT_DEV0`. No IRQ, no DMA, no CRG, pin control or mailbox page. The eMMC host stays never lent.
- **The image:** `jr510_accel` after `nvt_ts`, configurable, at a handoff number above `main`'s when it lands.
- **Orientation:** the second part of MOB's request, an orientation source for the compositor, is [100005-KRN-0385](100005-KRN-0385-the-compositor-turns-the-screen.md)'s, and stays there.

## Acceptance criteria

- [ ] `nodes` and `boot_abi_host` host tests: the tuple bound, a near miss refused, the order and the handoff.
- [ ] QEMU: `[INIT] jr510_accel NOT STARTED: NO DEVICE` on every other machine.
- [ ] On the POCO (MOB): the SC7A20 read through the lent page, for that phone and build only (MC-12.1).

## Related

[100005-MOB-0046](100005-MOB-0046-poco-c40-i2c5-accel-and-rotation.md), [100005-KRN-0361](100005-KRN-0361-the-jr510s-devices-in-init.md), [100005-KRN-0385](100005-KRN-0385-the-compositor-turns-the-screen.md).
