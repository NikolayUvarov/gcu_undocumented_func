# 205-DRV-0143 — the A733's HYM8563 RTC over I2C

**Type:** driver (`rtc` and an I2C transport) · **Owner:** `DRV`, delegated to MOB / Codex for the board work and its code (the maintainer's Orange Pi assignment, 2026-12-09); DRV reviews what touches a shared interface or driver · **Priority:** P2 · **Status:** in progress (2026-12-30: in `main`; the time read after three warm restarts on the board; the date's progression in the chip under MIND and a calendar write are open) · **Blocked by:** 100004-KRN-0366 and 205-KRN-0360 · **Main task:** [205](205-aarch64-boards.md) · **Roadmap:** H · **Constitution:** MC-12.1, MC-12.3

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

KRN numbered the binding 205-KRN-0360. The isolated check in c37d832de
(fast-test 1cc476e32) selected bus 31, CCU 11 and pins 15 in both
captured trees. Both had 85 nodes and no omissions. Three host binding
tests, 16 node tests, 14 FDT tests and five USB tree tests passed. The
CCU page is shared, and the controller page is separate. Under Ubuntu
the HYM8563 on bus 15 at 0x51 advanced, with PL10/11 on s_twi2.
The MIND trial still used a clock in memory and UTC over the cable.
That build predates the init and I2C binding tested below.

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
read and readback before adopting this policy on the board. The model predates
the read-only binding below. Keep the setting badge with rtc.

## DRV-mode reads on the MOB branch (2026-12-13)

Ubuntu on this unit reports bus 15, mode 1 (DRV), 400 kHz, with R_TWI2
running from R-APBS1 at 24 MHz. The selected tree has `twi_drv_used = 1`.
The kernel interface reports a progressing RTC on 15-0051. This is Linux
evidence only. The MIND boot at e1dca7872 predates this implementation.

The [pinned vendor driver's register definitions and transfer notes](https://github.com/orangepi-xunlong/linux-orangepi/blob/3de7a14a69f9e1fcbfec914c972a5398f0abd6d9/bsp/drivers/twi/twi-sunxi.c)
describe the v101 packet layout, 30% duty, explicit release of soft reset
after five microseconds, separate completion and receive events, and byte
engine status on errors. The independent polled implementation in
`sunxi_i2c/src/a733.rs` needs neither DMA nor an interrupt. Badge 2 permits
one register selector (zero) and a nine-byte read from 0x51. No scan,
calendar write or other transfer is granted. A sample reaches the caller
only after completion, exact count, drain, idle lines and a final error check.

The shared service comes from 100004-MOB-0006. Trial 10 exercised the A733 binding,
clock and pin setup and the scoped client under 205-KRN-0360. The host model in `tests/a733_i2c_host.rs` cannot
establish register behaviour, electrical timing or clock persistence.

### RTC client

The HYM8563 is a read-only source for the initial UTC value. On demand the
client checks the bus profile, reads two matching samples and starts a
monotonic clock in memory. Calls have a 100 ms deadline. No task waits for
the optional bus to start. A missing peer is retried on demand after one
second, other failures after 30 seconds. A successful operator or timed set
takes priority, remains volatile and is never replaced by a late sample.
No grant permits a physical set on this path.

### Trial 10 on the Orange Pi 4 Pro (2026-12-13)

Ubuntu read the HYM8563 on bus 15 at 0x51 before the trial. In MIND
`b32c8bd6d`, rtc saw an absent peer at 4.291 s and R_TWI2 started at
6.406 s. Restarting rtc after that exposed a bus error. UTC remained
unavailable and the Live agent could not establish TLS. The client now
reports the two failure classes independently, once each. The transport
captures the first fault's control, line, FIFO, event and status registers
before recovery clears them. No receive bytes are logged.

The in-memory diagnostic build `b4998e92b` reported CTRL 01010001,
BUS 000205C0, FIFO 00000001, EVENTS 06 and STAT F8 on R_TWI2. The
byte engine was idle but DRV held 01 (ninth-clock timeout), with the
selector still queued. The driver had cleared TIMEOUT_N. The next
build sets the eight-bit timeout field to its maximum when enabled
and retains the 10 ms software limit. It uses DRV status on error
when the byte engine has already returned to idle.

### Read and controlled warm restart on 2026-12-13

On the same trial 10 boot, replacing just sunxi_i2c with `36c51b878`
after the diagnostic pair made the next retry succeed. The HYM8563
supplied day 9843, second 32225. The shell returned 08:57:24, 08:57:25
and 09:02:22 UTC. After a warm restart Ubuntu reported 09:03:05 from
15-0051 while system time still read 08:33:17. Ubuntu later synchronized
its own time. Do not infer uninterrupted RTC retention through Ubuntu
from this observation.

The controlled Ubuntu to MIND restart used the HYM8563 reading
2026-12-13 09:06:59 UTC just before reboot. On the [trial 11
image](205-MOB-0023-a733-boot-and-device-baseline.md#native-trial-11-on-the-orange-pi-4-pro-2026-12-13)
at `2787405d717d`, rtc read day 9843, second 32860 (09:07:40 UTC)
from the chip at 6.500 s. No time server, operator setting or service
replacement was used on this boot. The clock then advanced in RAM.
This covers a warm restart only. The RTC grant is read-only. Calendar
writes and retention across loss of power have not been exercised.
The branch is awaiting review before landing.

### Warm restarts from Ubuntu into `main`, 2026-12-30

The round, its images and its limits: [the board's record](../docs/boards/orangepi4pro-a733-bringup.md#the-round-of-2026-12-30-main-on-the-board).

- Ubuntu set the chip from its own NTP time and restarted into MIND. On image M (bench tree `b8db2e7d1`: `main` 87ea347ca with 100005-DRV-0162 and 205-DRV-0163; manifest `0fb2ec6d4697b430`; the ring's SHA-256 `230dedbc994883842d8d0bf3266b7e232246bb09a78773f776657c4c0d9a4418`) `rtc` read day 9860, second 35859 (09:57:39 UTC) at 6.5 s; on image S (bench tree `28f6e304e`: M with 205-KRN-0449's part of `init` and bench-only lines in the loader and `rtc`; manifest `203baa443ddeb75b`; the ring's SHA-256 `b9c2090ed5e3db3ac95732f1cd1b171460ef309592fdc3cd202debf5f1c6ec28`) second 37616 (10:26:56 UTC) at 6.3 s. Four time servers then corrected the clock by +0.20 s and -0.36 s.
- So the chip keeps the time over a warm restart, to within its one-second reading.
- **Not shown:** a loss of power (the board has no cell, and the chip then sets its low-voltage flag), a write from MIND (the grant is read-only), and a second read of the chip later in the same boot. `rtc` reads it once and counts in memory from there.
