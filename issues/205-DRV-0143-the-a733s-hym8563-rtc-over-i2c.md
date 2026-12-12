# 205-DRV-0143 — the A733's HYM8563 RTC over I2C

**Type:** driver (`rtc` and an I2C transport) · **Owner:** `DRV`, delegated to MOB / Codex for the board work and its code (the maintainer's Orange Pi assignment, 2026-12-09); DRV reviews what touches a shared interface or driver · **Priority:** P2 · **Status:** in progress (2026-12-12, standalone register model) · **Blocked by:** 205-KRN-0360 and the I2C transport · **Main task:** [205](205-aarch64-boards.md) · **Roadmap:** H · **Constitution:** MC-12.1, MC-12.3

## Problem

MOB's request "A733 RTC after the first native baseline" (2026-12-11). Native b94bbd46b has no RTC node, and the `rtc` service reports no clock device. Linux's inventory names an HYM8563 on I2C. An MMIO RTC alias would be wrong.

It is one of the Orange Pi 4 Pro's milestones in [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md).

## Plan

- The I2C controller, clock and pin binding agreed with MOB and KRN. The I2C transport may be shared with 100004-MOB-0006.
- An HYM8563 back end in `rtc` beside the CMOS, PL031, sunxi and memory clocks, so that `timed` sets it and the updater's expiry checks read it.

## Acceptance criteria

- [ ] On the board (MC-12.1): a date read, its progression, and its persistence across a controlled boot, with exact IDs.
- [ ] The in-memory clock is not evidence of persistence.

## Related

- [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md): the board's baseline and its evidence.
- [the A733 audit](../issues-audit/2026-12-09-orangepi4pro-a733-audit.md): the inventory.
- `issues/requests-DRV.md`: MOB's request, now numbered here.

## Progress (2026-12-12)

MOB identified the Linux binding and prepared a standalone HYM8563 register
model with bounded snapshots and checked calendar programming. Ten host cases
passed against the existing UTC helpers, including every day in 2000–2099,
torn reads, voltage loss and interrupted writes. The isolated no_std model
compiled for AArch64 and x86_64. No runtime path is wired. No physical time,
battery, oscillator, century-bit behaviour or restart result is claimed.

### Register protocol under review

The isolated module in `rtc/src/hym8563.rs` and its host model
`tests/hym8563_host.rs` exercise one addressed transport. A read needs two
matching calendar snapshots in three attempts. A set validates UTC days and
seconds, stops and verifies the clock, writes all seven fields in one burst,
checks them, restarts and verifies the result within a tick. On a partial
calendar transfer the chip can remain stopped until an authorised full set.
A failure during restart leaves its state unknown. Do not use a stopped or
low-voltage clock for persistent time.

The [HYM8563 register tables](https://m5stack.oss-cn-shenzhen.aliyuncs.com/resource/docs/datasheet/unit/rtc/HYM8563_Datasheet_V2.2_cn.pdf)
describe C=0 for 2000–2099. The [Linux driver](https://github.com/torvalds/linux/blob/master/drivers/rtc/rtc-hym8563.c)
notes unreliable retention of that bit. The model refuses C=1. Check a real
read and readback before adopting this policy on the board. Runtime integration
is pending the bus service and init grants. Keep the setting badge with rtc.

KRN numbered the binding 205-KRN-0360. The isolated check in c37d832de
(fast-test 1cc476e32) selected bus 31, CCU 11 and pins 15 in both
captured trees. Both had 85 nodes and no omissions. Three host binding
tests, 16 node tests, 14 FDT tests and five USB tree tests passed. The
CCU page is shared, and the controller page is separate. Under Ubuntu
the HYM8563 on bus 15 at 0x51 advanced, with PL10/11 on s_twi2.
The MIND trial still used a clock in memory and UTC over the cable.
The binding is not yet wired to init or an I2C service.
