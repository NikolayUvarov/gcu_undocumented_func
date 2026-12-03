# 100004-KRN-0328 — A wait or deadline sooner than the aarch64 tick ends on time, not on the next 10 ms tick

**Type:** kernel (aarch64 timer) · **Owner:** `KRN` · **Priority:** P2 · **Status:** open (2026-12-03: recorded from MOB's report) · **Blocked by:** — · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md), for MOB's 100004-MOB-0022 · **Constitution:** MC-12.3, MC-12.9

## Problem

aarch64's tick is 10 ms: `TICK_MS`, 100 Hz on the EL1 virtual timer, chosen as x86's 1 ms tick cost an idle QEMU too much host time (000-KRN-0083). A wait or a receive timeout shorter than that ends on the next tick.

MOB saw it on the Orange Pi Zero Plus2 (`KRN/2026-12-03T1138Z-MOB-…`):
- `wlan`'s 1 ms wait while busy and `bcm_fmac`'s 10 ms poll both end on ticks;
- the gateway's ping over Wi-Fi is 10 to 30 ms when idle.

Not measured beyond that board (MC-12.9).

## Plan

1. **Arm the timer for the nearest deadline.** Each CPU's EL1 virtual timer is armed for the nearest deadline among the waits and timeouts of its tasks, when that is sooner than the next tick. The tick stays for accounting and the boot CPU's watchdog feed.
2. **Rejected: a shorter tick.** It is the smaller change, but it costs every CPU an interrupt more often, idle or not. Measure it against the one-shot before choosing.
3. **x86 is unchanged.** Its 1 ms tick already bounds a wait.

## Acceptance criteria

- [ ] Every QEMU group on both architectures passes.
- [ ] A test shows a 1 ms receive timeout on aarch64 QEMU ending within a stated bound, not at 10 ms. QEMU's own timing is the evidence there only.
- [ ] On the H5 (MOB's run): the ping and `wlan`'s busy turn timed again. Not claimed until seen.

## Related

- 000-KRN-0083: the aarch64 tick.
- 100004-KRN-0327: buffer calls on the boards.
- 100004-NET-0108: `wlan`'s asks.
