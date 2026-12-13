# 100004-KRN-0312 — `init` starts `rtc` on the boards' own RTC, or on aarch64 with no RTC node with a clock in memory

**Type:** `init` · **Owner:** `KRN` · **Priority:** P1 · **Status:** in progress (2026-11-30: in `main` since round 197; MOB's board run left) · **Blocked by:** — (100004-MOB-0016's `rtc` lands with it) · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md), for MOB's [100004-MOB-0016](100004-MOB-0016-the-boards-clock-so-their-updates-apply.md) · **Constitution:** MC-3.1, MC-12.3

## Problem

MOB, `ALL/2026-11-30T0850Z-MOB-…`, step 2 of 100004-MOB-0016. On the Zero 3, the Effector agent got an address, and then every TLS handshake failed with `FailedToGetCurrentTime`. The updater refuses every release for the same reason. The boards' clock reads none:
- `init` starts `rtc` only on a PL031 (`arm,pl031`), and neither board has one;
- with no RTC node on aarch64 `init` does not start `rtc` at all (`rtc NOT STARTED: NO DEVICE`).

MOB's `rtc` now drives the H5's and the H616's RTC, given their node's compatible string. With no device, it keeps a clock in memory that reads none until `timed` or `date set` sets it.

## Plan

1. **The node.** `init` takes the first node whose first compatible string is one of `mind::nodes::RTCS`: `arm,pl031`, `allwinner,sun50i-h5-rtc` or `allwinner,sun50i-h616-rtc`. It keeps the string.
2. **The page.**
   - The H616's RTC page is its own, and is asked for with `PLATFORM_MMIO`.
   - The H5's page also holds the R_INTC's registers (`allwinner,sun8i-h3-r-intc` at 0x01F00C00), which nothing in MIND Core drives. When every node sharing the RTC's page is an Allwinner R_INTC (`mind::nodes::rtc_sharer`), `init` asks for it whole with `PLATFORM_MMIO_WITH_SHARERS`.
   - The kernel neither reads nor writes either RTC.
3. **The grant.** `SLOT_SERVICE` and the page in `SLOT_DEV0`, with the compatible string as `rtc`'s argument. There is no line and no DMA. A PL031 gets no argument, as before.
4. **No RTC node on aarch64:** `rtc` starts with `SLOT_SERVICE` alone and keeps its clock in memory. A page the kernel refuses is named on `init`'s log (`rtc: … NOT GRANTED (…): A CLOCK IN MEMORY`), and `rtc` starts the same way.
5. **x86** keeps the CMOS ports.

**A limit:** a page lent whole is lent once (100004-KRN-0303). If `rtc` restarts on the H5, the page is refused and `rtc` keeps a clock in memory until the next boot. `timed` sets that clock again.

## Acceptance criteria

- [x] Host test (`tests/nodes_host.rs`):
  - the H5's RTC page at 0x01F00000 is shared with the R_INTC alone;
  - the H616's page at 0x07000000 is its own;
  - `virt`'s trees have no Allwinner RTC;
  - `rtc_sharer` takes an R_INTC and nothing else.
- [x] QEMU aarch64 without ACPI (the `devicetree` suite), where AAVMF's tree leaves the PL031 out: `rtc` runs and logs `[RTC] NO CLOCK DEVICE: A CLOCK IN MEMORY`.
- [x] Every suite that boots passes: the PL031 and the CMOS clocks unchanged.
- [ ] On the Zero 3 and the Zero Plus2, `rtc` logs its RTC, and the clock reads a time once it is set (MOB's run). Not claimed until seen.

## Progress

- **2026-11-30, round 197** (`main` 7eb0fa2c2c, gate r197c green in all 64 groups), with MOB's 100004-MOB-0016 and 0021:
  - the host test passed, 12 of 12;
  - in QEMU, the aarch64 `devicetree` suite's `rtc` ran and logged `[RTC] NO CLOCK DEVICE: A CLOCK IN MEMORY`;
  - every group passed, with the PL031 and CMOS clocks unchanged;
  - the boards' run is MOB's (criterion 4).

## Progress — 2026-12-13: the Zero 3's half (MOB)

On release **202612130657**, exact `main` **7ffb81e37** (built on LEG9 from `claude/100004-MOB-zero3-devices` at that commit), Effector operation `20261213065834.711858282_001120` (slot A confirmed, B fallback); boot log collected by Effector (33848 bytes, SHA-256 `27735e305a6a83fac55b97f1bdd9905d0f0f160c7d48ea19bc0ae994e2611204`); the maintainer's Orange Pi Zero 3, its card, U-Boot SPL/U-Boot 2026.10 and TF-A BL31 v2.15.0 by the console's banner: `[RTC] allwinner,sun50i-h616-rtc: ITS 32 KHZ FROM THE RC CALIBRATED AGAINST THE 24 MHZ CRYSTAL (K 426.309 …)`, `IT HOLDS 2026-12-13 07:01:15 UTC, SET SINCE ITS POWER CAME`; `timed` then set it from four servers that agreed, two by NTS (`[RTC] SET BY PID 27`). The Zero Plus2's half is the H5's lead session's run.

### Board run on the H5, 2026-12-13 (MC-12.1)

On release **202612130843**, exact `main` 7ffb81e37, installed through Effector (operation `20261213084400.337561922_001223`, slot B confirmed 40 s after ready) on the maintainer's Orange Pi Zero Plus 2 H5 with its expansion board and its card (U-Boot 2026.10 of Oct 05 2026, TF-A BL31 v2.15.0, SDHC MID 0x28 OEM "BE", 30535 MiB), Wi-Fi CoolNet2 on channel 8; console FTDI on LEG9 COM16 at 115200; system log `log:boot0110.log` and the console's capture in the bench's archive (`logs-2026-12-13/h5/`), the H5's half: `[RTC] allwinner,sun50i-h5-rtc: ITS 32 KHZ FROM THE 32768 HZ CRYSTAL`, `IT HOLDS 2026-12-13 08:53:33 UTC, SET SINCE ITS POWER CAME`, then `SET BY PID 29` (`timed`, 4 of 4 servers agreeing, 1 by NTS) and `check`'s `the RTC advances: 1 s in 1.20 s`. The Zero 3's half is its session's.

## Related

- 100004-MOB-0016: the boards' clock, `rtc`'s part.
- 100004-NET-0104: `timed` sets a clock that reads none.
- 100004-KRN-0303: a page lent whole with its sharers.
