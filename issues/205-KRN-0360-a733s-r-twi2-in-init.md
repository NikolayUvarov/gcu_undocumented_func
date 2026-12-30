# 205-KRN-0360 — The A733's R_TWI2 in init: the I2C bus service's binding and a client for `rtc` scoped to one address

**Type:** `init`, the loader's handoff · **Owner:** `KRN`; MOB / Codex may make it on its own branch under this number (delegated 2026-12-12) · **Priority:** P2 · **Status:** in progress (2026-12-30: all four board checks seen; the host test's and the suites' criteria to be confirmed by KRN) · **Blocked by:** the I2C bus service and its interface (205-DRV-0143, MOB; DRV reviews the shared interface) · **Roadmap:** H / [205](205-aarch64-boards.md) · **Constitution:** MC-1.5, MC-2.3, MC-3.1, MC-12.1, MC-12.3, MC-12.4

## Problem

MOB's request of 2026-12-12 ("A733 R_TWI2 binding for the HYM8563"), for [205-DRV-0143](205-DRV-0143-the-a733s-hym8563-rtc-over-i2c.md) and [100004-MOB-0006](100004-MOB-0006-i2c-and-the-h5s-sensors.md).

- **What the board has, as captured by MOB from Linux:**
  - the Orange Pi 4 Pro's always-on TWI, `allwinner,sunxi-twi-v101` at 0x07085000, length 0x400 (`twi15`, `s_twi2`), enabled;
  - interrupt cells 0/205/4, pins PL10 and PL11, a target of 400 kHz;
  - R_CCU clock 16 and reset 6. These are the provider's indices, not register bits;
  - the HYM8563 as an I2C child at seven-bit 0x51. The AC101 at 0x1a is disabled on this unit.
- **What is missing:** nothing starts an I2C controller on the A733, and `rtc` has no way to reach a chip on a bus. `rtc` reports no clock device on the native boot.
- **No system-call ABI change is asked.** A new boot image changes the loader's handoff in `common/abi.rs`, which is why this is a `KRN` task.

## Plan

The model is [205-KRN-0352](../issues-done/205-KRN-0352-a733s-gmac-in-init.done): an exact binding, narrow grants, setup writes by the kernel.

1. **The image.** The bus service (205-DRV-0143's) becomes a boot image on aarch64, before `rtc`, with the loader's handoff one higher.
   - It takes the next handoff number after whatever is in `main` when it lands. If 205-KRN-0352 (handoff 47) is not in `main` yet, the two must not both claim 47.
   - It is configurable in `init/src/services.rs`, and `rtc` does not need it to start.
2. **The binding.** init starts it only on the complete tuple:
   - the root's compatible;
   - the node's compatible;
   - its single range, exactly 0x07085000 + 0x400;
   - `status = "okay"`.

   Any other tuple is refused with one line saying which part differs, before any register is written. It is not inferred from another board's layout.
3. **The grants.**
   - `SLOT_DEV0`: the controller's registers, bounded to the node's range (`PLATFORM_MMIO`).
   - **A shared page.** If the 4 KiB page also holds another controller that the tree enables or that init gives to anyone, the binding is refused. A page is never lent to two services.
   - **The interrupt.** None while the service polls. An interrupt grant (SPI 205, level) is a later step of this task, once the line is qualified on the board.
   - **Its endpoint** for clients, with the badge right.
4. **Clocks, reset and pins.**
   - These are set by the kernel's masked writes (`NODE_UPDATE`), from a fixed list in `common/`, as 205-KRN-0352 does.
   - The list holds only values qualified from the pinned vendor source and MOB's capture. R_CCU index 16 and reset 6 are translated to registers there, not guessed.
   - Neither R_CCU nor R_PIO is lent to the service or to `rtc`.
5. **The client for `rtc`.**
   - init gives `rtc` a badged client of the bus service, and the badge names address 0x51.
   - The service refuses any other address from that client by its badge. It does not trust an address `rtc` sends.
   - The client allows a bounded write, and a write then a read with a repeated START, each with a length limit the interface states.
   - `rtc` keeps its present setting authority. It gets no bus registers, and the chip is not treated as an MMIO clock.
6. **Failures.** Each of these leaves the board booting without a persistent clock, with one line in the log:
   - an absent, disabled, conflicting or malformed node;
   - a missing clock or reset;
   - a timeout or no acknowledge;
   - a refused foreign address.
7. **A host test** with a synthetic tree:
   - the exact tuple is bound;
   - a different range, compatible, root or status, and a shared page with an enabled neighbour, are each refused before any write;
   - the write list matches MOB's capture;
   - the service refuses another address from `rtc`'s badge.

## Acceptance criteria

- [ ] The host test as above, failing on `main` before the change.
- [ ] The QEMU suites unchanged. The new image is in aarch64's image list, and a handoff that differs is refused (MC-12.4).
- [x] On the A733, recorded with the firmware and build IDs (2026-12-30, below):
  - the controller starts;
  - `rtc` reads the HYM8563 through the bus service;
  - a foreign address from `rtc`'s client is refused;
  - a boot with the binding refused still reaches the shell.

  The date's progression and persistence are 205-DRV-0143's criteria. A compile or Linux's driver is not evidence for any of these (MC-12.1).

## Related

- 205-DRV-0143: the HYM8563 back end in `rtc` and the I2C transport (MOB, reviewed by DRV).
- 100004-MOB-0006: the H5's TWI, which may share the transport.
- [205-KRN-0352](../issues-done/205-KRN-0352-a733s-gmac-in-init.done), [205-KRN-0343](205-KRN-0343-a733s-usb-controllers-in-init.md) and [205-KRN-0344](205-KRN-0344-a733s-sd-controller-in-init.md): the same kind of delegation.

## Binding work (2026-12-13)

The Linux 5.15.147-sun60iw2 capture on this Orange Pi 4 Pro identifies
R_TWI2 in DRV mode, PL10/11 function s_twi2, 10 mA, pull-up. R-APBS1
reports pll-ref at 24 MHz. The [R_CCU table](https://github.com/orangepi-xunlong/linux-orangepi/blob/3de7a14a69f9e1fcbfec914c972a5398f0abd6d9/bsp/drivers/clk/sunxi-ng/ccu-sun60iw2-r.c),
[R_PIO mux](https://github.com/orangepi-xunlong/linux-orangepi/blob/3de7a14a69f9e1fcbfec914c972a5398f0abd6d9/bsp/drivers/pinctrl/pinctrl-sun60iw2-r.c)
and [type 1 layout](https://github.com/orangepi-xunlong/linux-orangepi/blob/3de7a14a69f9e1fcbfec914c972a5398f0abd6d9/bsp/drivers/pinctrl/pinctrl-sunxi.c)
agree with these five Linux register reads.

| Block + offset | Value | Fields used by init |
| --- | --- | --- |
| R_CCU + 0x10 | 0x04000000 | parent 4, divider 1, check only |
| R_CCU + 0x19c | 0x00050005 | bit 18 reset deasserted, bit 2 gate on |
| R_PIO + 0x04 | 0x00ff33ff | PL10 and PL11 function 3 |
| R_PIO + 0x18 | 0x00110011 | both drive fields 0 |
| R_PIO + 0x24 | 0x00500005 | pull fields 1 |

Only the two pins and this controller's bits may change. A different
shared bus clock refuses the grant. No register writes were made to
the running Linux board. See the native trial below for the observed result.

The 100004-KRN-0366 image is shared. The RTC has to serve the VFS before
that VFS can supply services.txt for the optional I2C bus. Init can mint
the HYM8563 badge on the keeper before the bus starts. The read-only
client must handle an absent peer without delaying the boot. This first
step does not grant the calendar write needed for a persistent set.

### Trial 11 on the Orange Pi 4 Pro (2026-12-13)

[205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md#native-trial-11-on-the-orange-pi-4-pro-2026-12-13)
records the firmware, image and timing. The controller started and rtc
obtained a hardware sample through the client. The host model refused
other addresses before MMIO. The two negative hardware cases, a foreign
address and a refused binding followed by a shell, remain open.

### For 205-KRN-0400's landing request (2026-12-23)

The A733's binding of R_TWI2 and `rtc`'s client of it go to `main` with that branch. The two negative cases on the
hardware, a foreign address and a refused binding followed by a shell, are still open, so this issue stays open.

### `sunxi_i2c` stopped starting once `aic8800` came before it (found 2026-12-23)

- **The fault** is in 205-KRN-0400's branch, not in `main`. `services::MOVED` starts `aic8800` right after `sunxi_i2c#1`, and
  `aic8800` is lent R_PIO's whole page. The kernel refuses `NODE_UPDATE` in a lent range, so `init` could no longer open
  R_TWI2, whose pins PL10 and PL11 are on that page: `A733 R_TWI2 SETUP FAILED (Rights)`, `sunxi_i2c NOT STARTED`, and
  `rtc` said `HYM8563 Bus(Peer), CLOCK IN MEMORY`. The board's logs of 2026-12-19 and 2026-12-20 have these lines. Those
  of 2026-12-16, before the order changed, have the HYM8563's time.
- **What it costs.** This board's clock chip has no battery, so it keeps the time only across restarts without a power loss.
  - After such a restart the fault takes that time away: MIND has none until NTP answers, and a TLS session needs one.
  - After a power-off the chip says its low-voltage flag, and the time comes from NTP with the fix or without it.
- **205-KRN-0400's first landing request missed it,** though these logs were at hand. That request (2026-12-23 13:35 UTC) was
  withdrawn.
- **The fix** (`init/src/r_pio.rs`). `init` opens R_TWI2 as it lends the page: the bus first, then the loan. `sunxi_i2c`'s own
  start hears the answer kept from then. The kernel's rule is unchanged, and so are the start order and the grants. No
  other board is touched.
- **The other writes on that page** come before the loan: S_TWI0's (`sunxi_i2c#1` starts before `aic8800`) and
  `aic8800`'s own setup of PM1. A restart of `sunxi_i2c`, `sunxi_i2c#1` or `aic8800` uses the capabilities kept from its
  first start and makes no `init` write.
- **The limit.** While `aic8800` holds the page, `init` cannot set PL's pins again. A bus whose pins were changed after the
  boot stays so until a reboot.
- **Host test:** `tests/a733_twi_host.rs` runs `init`'s real start order over the kernel's rule. The order alone gives the
  board's `Rights`, and the bus opens with the fix.
- **Not shown yet:** the board has not run this build (MC-12.1). The next round is to read the HYM8563 with `aic8800`
  up on the same boot: the chip written from Ubuntu first, then a restart without a power loss. After a cold start
  `HYM8563 LowVoltage` is the expected line, not a failure.

### The A733 on `main`, 2026-12-30: the four board checks

The round, its images and its limits: [the board's record](../docs/boards/orangepi4pro-a733-bringup.md#the-round-of-2026-12-30-main-on-the-board).

- **The controller starts and `rtc` reads the chip.** On image M (bench tree `b8db2e7d1`: `main` 87ea347ca with 100005-DRV-0162 and 205-DRV-0163; manifest `0fb2ec6d4697b430`; the ring's SHA-256 `230dedbc994883842d8d0bf3266b7e232246bb09a78773f776657c4c0d9a4418`): `HYM8563 SEED DAY 9860 SECOND 35859 UTC` at 6.5 s, right to the second against NTP 11 s later. Before `sunxi_i2c` starts, `rtc`'s first read says `HYM8563 Bus(Peer), CLOCK IN MEMORY` (3.6 s); that line alone is not a failure.
- **A foreign address is refused.** On image S (bench tree `28f6e304e`: M with 205-KRN-0449's part of `init` and bench-only lines in the loader and `rtc`; manifest `203baa443ddeb75b`; the ring's SHA-256 `b9c2090ed5e3db3ac95732f1cd1b171460ef309592fdc3cd202debf5f1c6ec28`), `rtc` asked the bus for 0x1A once through its own client, a bench-only line. It got `Denied` and nine zero bytes, and `sunxi_i2c` logged `REFUSED TO PID 3`. The same boot then read the clock chip.
- **A refused binding still reaches the shell.** On image T (S's build; the loader wrote `fail` over R_TWI2's `okay` in its copy of the tree; the ring's SHA-256 `3884633715c8eb20ae445c40c6d18fc1cba4358e7fa6287f4e8f8c74eb6706c6`) `init` said `A733 R_TWI2 BINDING REFUSED, R_TWI2 CONTROLLER`, did not start `sunxi_i2c`, and gave `rtc` a clock in memory. The shell and its script ran for 19 minutes, four time servers set the clock at 16 s, and the Effector agent was accepted 17 s after READY.
