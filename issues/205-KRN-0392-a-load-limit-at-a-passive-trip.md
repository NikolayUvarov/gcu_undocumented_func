# 205-KRN-0392 — A load limit at a passive trip: a budget for the application band a badged client tightens

**Type:** kernel, ABI · **Owner:** `KRN` · **Priority:** P2 · **Status:** open · **Blocked by:** — · **Roadmap:** D, H / [205](205-aarch64-boards.md) · **Constitution:** MC-3.5, MC-3.13, MC-12.3, MC-12.4

## Problem

DRV's question (`KRN/2026-12-16T0404Z-DRV-a733-thermal-sensor-in-init-a-restart-client-and-a-load-limit.md`, item 4, for 205-DRV-0153).
- On the Orange Pi 4 Pro, Linux cools the CPUs at 70 and 90 °C with cpufreq. Uncooled, the board reached 96.5 °C.
- MIND has no frequency or idle control. The thermal driver should not hold process control.

## Plan

KRN chose DRV's option (a) on 2026-12-16:
- **The budget.** The kernel holds one budget for the application band (`BAND_APPLICATION`): the share of each period its tasks may run together, beside each task's own scheduling context.
- **Who sets it.** A client badged for it may tighten the budget and release it. Here that is the thermal driver at a passive trip.
- **What it does not touch.** No clock or voltage is written, and the system band is not limited.

Why (a):
- it needs no clock knowledge, so it works on every board;
- the time it takes away is spent in WFI, which is what lowers the heat;
- a PLL cap (option c) would be the A733's alone, and idle injection (option b) is the same budget seen per CPU.

The call is a new ABI step, with its version and transition (MC-12.4). The budget's grant and its holder are accounted as MC-3.13 asks. The profile says what it limits and what it does not (MC-12.3). Until it exists, the driver logs every trip.

## Acceptance criteria

- The call and its badge, refused to any other holder; host and QEMU tests that a tightened budget lowers the application band's run time and leaves the system band alone.
- On the A733, with DRV: the temperature under load with the limit and without it, recorded with the build.

## Related

205-DRV-0153 (on DRV's branch), [100004-KRN-0371](100004-KRN-0371-the-zero-3s-thermal-sensor-in-init.md).
