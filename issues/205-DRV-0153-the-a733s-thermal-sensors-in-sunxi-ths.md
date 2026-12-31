# 205-DRV-0153 — The A733's thermal sensors in `sunxi_ths`: calibration, the tree's trips, and a restart at a critical trip

**Type:** driver (`sunxi_ths`), with init's part approved by KRN (`ALL/0b33a9706`) · **Owner:** `DRV` (the A733's Claude session; landing completed by MOB on `agy/205-DRV-0153-thermal-stack`) · **Priority:** P1 · **Status:** in progress (2026-12-19: trial 17 and the shared window read five calibrated sensors on the board; init's part approved with conditions met; passive-trip load limit tracked in 205-KRN-0392) · **Blocked by:** 205-KRN-0392 for the passive-trip application-band budget · **Main task:** [205](205-aarch64-boards.md) · **Roadmap:** H / 205 · **Constitution:** MC-3.1, MC-3.7, MC-3.12, MC-5.1, MC-6.4, MC-12.1, MC-12.3

## Problem

MOB's request "A733 peripheral work after first boot", P1 thermal, in `requests-DRV.md`, for [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md).

- The Orange Pi 4 Pro reached 96.5 °C in Ubuntu before cooling was fitted (radiators and a fan were added on 2026-12-15, per the recorder team's notes).
- MIND Core reads none of the A733's temperatures, so a Live run says nothing when the chip heats.
- The H616/H5 driver (100004-DRV-0147) does not fit: the A733's block has five sensors, its own conversion, calibration and SID layout.

## Linux reference on the board, 2026-12-16

Ubuntu on NVMe, Linux 5.15.147-sun60iw2, the recorder demo running (load average 6). Read-only: sysfs, `/proc/device-tree` and `/dev/mem` peeks.

- **The node:** `ths@2522000`, `allwinner,sun60iw2p1-ths`, reg 0x02522000 + 0x500, alone in its page (GPADC at 0x02521000, LRADC at 0x02524000). `clocks = <&ccu 188>, <&ccu 186>` ("bus", "gpadc"), `resets = <&ccu 68>`. No `nvmem-cells`, no interrupt.
- **Clocks and reset** (vendor `ccu-sun60iw2.c` and its bindings): CLK_THS0 is CCU +0xFE4 bit 0, RST_BUS_THS0 +0xFE4 bit 16, CLK_GPADC0_24M is +0xFC0 (gate 31, mux 26:24, M 4:0). Linux left 0x00010001 and 0x80000000.
- **The setup Linux left:** CTRL0 0x01DF002F, ENABLE 0x1F, PERIOD 0x0001C000, +0x20 0x1F, filter 0x5.
- **The sensors**, from the tree's thermal zones: 0 the big CPUs, 1 the DRAM, 2 the NPU, 3 the little CPUs, 4 the GPU. Zones 5 to 7 ("idle", "skin") are virtual and read sensors 0 and 3.
- **The conversion** (vendor `sunxi_thermal.c`, `sun60iw2_calc_temp`): m°C = (count − 2822) × −62 above count 1769, else (count − 2835) × −59. Five counts read together with sysfs matched exactly: 0x71A 62.248 °C, 0x772 56.792, 0x74E 59.024, 0x6D6 64.015, 0x76B 57.226.
- **The calibration:** the SID's three words at 0x03006244 (efuse values from +0x200, offsets 0x44, 0x48, 0x4C). The factory temperature was 25.4 °C. Computed as `sun60iw2_ths_calibrate` does, they give 0x7EF 0x7EE 0x7F3 0x7F9 0x7EB. Linux had written exactly those words: 0x07EE07EF 0x07F907F3 0x000007EB.
- **Trips:** both CPU zones passive at 70 and 90 °C, critical at 110 °C. GPU passive at 60 and 90 °C, critical at 110 °C. NPU and DRAM critical at 110 °C.
- **The CPU clocks** (vendor `ccu-sun60iw2-cpupll.c`, block 0x08870000): little 0xF8804500 (N 69), big 0xF8804D00 (N 77), DSU 0xF8801E00 (N 30), all from their own PLL with P 0. From the 26 MHz dcxo these are 1794, 2002 and 780 MHz, as `clk_summary` and cpufreq reported.

## Plan

1. **The driver** (`sunxi_ths/src/a733.rs`):
   - the setup as Linux's, each register read back. Registers that all read zero are called unclocked.
   - the calibration from `sid=` (24 hex digits). A missing factory temperature, a value outside 12 bits, or a half that does not take its value leaves that sensor's temperature **UNKNOWN**. The log never shows a guessed number.
   - polling each second. A count of 0 or 0xFFF, or a value outside −40..150 °C, is unknown. +0x20 is the per-sensor new-sample status, cleared by writing it. A sensor without a new sample for ten polls is **stale**: its temperature is unknown until it samples again.
   - a fault in the setup is logged once, and the driver then waits instead of exiting, so init does not restart it in a loop.
   - one line a minute, and at once when a sensor moves 5 °C. A line when a trip of the tree is reached, and when the sensor falls 3 °C below it.
   - **Protection:** a critical trip held for three polls asks init for an orderly restart. This uses a lifecycle client badged to ask only that. One-shot MIND runs return to Ubuntu, whose cpufreq cooling and critical shutdown apply. Without the client there is only the line.
2. **init's part, KRN's** (asked in `KRN/` on `internal-dev-messages`):
   - 100004-KRN-0371's table gets an A733 profile on the exact root. The SID is found at its address, since the tree has no cell. The page must be unshared.
   - masked writes +0xFE4 (mask 0x00010001) and +0xFC0 (mask 0x8700001F, value 0x80000000), each read first.
   - the SID's three words read with mask 0 and passed as `sid=`. The SID is never lent.
   - on the A733 only, a `BADGE_REBOOT` lifecycle client for `sunxi_ths`.
   - one boot line of the CPU clocks from seven mask-0 reads of the CPU PLL block (`common/a733_cpu_clock.rs`).
3. **Not here:** slowing load at a passive trip. MIND has no frequency or idle control, and a sensor driver should not hold process control. KRN is asked for the mechanism. No clock or voltage is raised or written.

## Acceptance criteria

- [x] Host tests: `tests/sunxi_ths_host.rs` (8 A733 cases: Linux's setup, the board's conversion and calibration vectors, unknown and out-of-range values, trips with hysteresis, one restart after three critical polls, stale counts), `tests/sunxi_ths_nodes_host.rs` (4 A733 cases on a synthetic vendor-shaped tree), `tests/a733_cpu_clock_host.rs` (3 cases). The captured board tree (not in the repository) bound THS 20, CCU 10, SID 18 and the CPU PLL block 9 with 85 nodes and none left out.
- [x] `sunxi_ths` and `init` build for aarch64.
- [x] On the A733, with the build and firmware named: init's writes and `sid=`, the calibration words equal to Linux's, five temperatures beside an Ubuntu reading taken before and after, and the CPU clock line (trial 17, below).
- [x] KRN's review of init's part (`ALL/2026-12-16T0801Z-KRN-the-thermal-stack-zero3-devices-0371-drv-0153.md`, `0b33a9706`): approved with conditions implemented on `agy/205-DRV-0153-thermal-stack` (`the_sids_node_is_kept_by_init_and_never_minted_for_sunxi_ths` and `the_restart_only_lifecycle_client_is_minted_only_for_the_a733_profile` in `tests/sunxi_ths_nodes_host.rs`, H5 binding omitted until `sunxi_ths` drives the H5, and `sunxi_ths` listed among reboot-right holders in `docs/profile/aarch64/tcb.md`, `docs/profile/aarch64/README.md` and `docs/profile/bootstrap.md` under MC-3.7, MC-3.12); landing queued.
- [ ] A passive-trip load limit (numbered `205-KRN-0392` by KRN in `ALL/0b33a9706`).

Host tests are not evidence of the board (MC-12.1), and readings are the controller's, not a thermometer's.

## Board trials, 2026-12-16

Both were one-shot Live boots from the cardless NVMe boot, firmware uImage `856589050d26`, launcher `585a56e49531`, `BOARD.DTB` `360316301b5a`. Each was staged on the MIND partition with full readback, and the original image was restored afterwards and read back. The partition table, the EFI partition's files and Ubuntu were unchanged.

**Trial 16.** The image was the bench merge `claude/205-DRV-0153-a733-trial` at `76a30f189`: 8d633f634, this branch at 1b4dac5a5 and the live-control packager. ISO sha `d1f01708…`.
- init opened CCU +0xFE4 (0x00000000 → 0x00010001); +0xFC0 was 0x80000000 already.
- `sunxi_ths` read CTRL0, the filter and the period back. Then it refused: `REGISTER 0x20 READ BACK 0x00000000, NOT THE 0x0000001f WRITTEN`. It exited, and init restarted it into quarantine.
- +0x20 is the sample status, cleared by writing it. Linux reads 0x1F there because nothing clears it. Fixed in 5446d2522, which also makes a setup fault wait instead of exit.
- The HYM8563 had its low-voltage flag set and the policy named no time server. Every TLS handshake failed (`FailedToGetCurrentTime`), so the Live agent never connected.
- The cable log, fetched later by the coordinator, gave the CPU clock line: little and big 1014 MHz (PLL N 39), DSU 780 MHz.

**Trial 17.** The image was `claude/205-DRV-0153-a733-trial` at `22fefb477`, with 5446d2522 and the packager's `--time-server`. ISO sha `48e3370e…` after seeding (`20fec3c7…` before). The manifest was `5e338523273dab49` (test key), 61 images, slot A.
- Before arming, Ubuntu's chrony-synchronised clock was written to the RTC, whose flag cleared. The RTC seeded MIND at 5.6 s and TLS verified the server at 8.6 s. timed set the clock at 16 s: 4 of 4 servers agreed, offset −478 ms.
- init: CCU +0xFE4 0x00000000 → 0x00010001, +0xFC0 unchanged.
- `sunxi_ths` at 5.5 s: counts before calibration 0x8a8 0x8b0 0x8c3 0x8a6 0x8a5. The calibration it wrote was CPU-BIG 0x7ef, DDR 0x7ee, NPU 0x7f3, CPU-LITTLE 0x7f9, GPU 0x7eb, words 0x07ee07ef 0x07f907f3 0x000007eb. These are exactly the words Linux writes on this chip.
- MIND's readings during six minutes under the Live desktop and aquarium, with the fan fitted:

  | Uptime | CPU-BIG | DDR | NPU | CPU-LITTLE | GPU |
  |---|---|---|---|---|---|
  | 6 s | 36.5 °C | 36.0 °C | 35.8 °C | 37.5 °C | 35.5 °C |
  | 126 s | 33.4 °C | 33.8 °C | 32.7 °C | 34.7 °C | 32.7 °C |
  | 366 s | 32.9 °C | 31.7 °C | 31.6 °C | 33.6 °C | 31.8 °C |

  All five sensors sampled at each poll; no stale line was logged. No trip was reached.
- The CPU clock line was the same as in trial 16: 1014 MHz on both clusters, DSU 780 MHz. MIND runs below Linux's 1794 and 2002 MHz.
- Ubuntu before the boot, under the recorder's load (load average 5, 1794/2002 MHz), read big 50–52, DDR 43–47, NPU 46–47, little 54–56, GPU 46–51 °C.
- Ubuntu after the return, 30 s into its own boot at full clock, read big 46–49, DDR 42–45, NPU 41–44, little 48–51, GPU 42–44 °C. The calibration words were again 0x07ee07ef 0x07f907f3 0x000007eb.
- The two systems run different loads and clocks, so the readings are not a matched pair. What matches exactly is the calibration and the conversion of a given count.
- The Effector server refuses `reboot` and `system_restart` as operation kinds. The return to Ubuntu went through the effector485 cable on COM17 (`hello`, `log`, `reboot`).
- Logs, private to LEG9: `~/.local/share/mind-bench/a733-trial17/` (ring logs `efeaa59eced4…` and `2832a36e19ea…`, the cable log, the Ubuntu readings).

Evidence for this board and these builds only (MC-12.1). The readings are the controller's, not a thermometer's.

**Shared window, 2026-12-16 10:37–10:49 UTC.** This boot ran under the maintainer's word to MOB of 2026-12-16 (about 07:00 UTC): «Батарейки нет. Камеру использовать можно, устройство твоё, работай с ним полностью».
- The image was `claude/205-MOB-0023-a733-window-1216` at d21bbb077 (this branch's driver, 205-DRV-0141's Wi-Fi, 178-KRN-0341's NPU identity), packaged with `--trial`. ISO sha 75db660d… before seeding and 65850377… after.
- `sunxi_ths` again wrote 0x07ee07ef 0x07f907f3 0x000007eb. It read 37.4/36.8/36.4/37.9/36.7 °C at 6 s and 32.1/31.3/31.2/33.6/31.1 °C at 546 s (big, DDR, NPU, little, GPU). No stale sensor and no trip.
- The CPU clocks were the same as before: 1014/1014/780 MHz.
- **The board has no RTC backup cell** (the maintainer's word above). A cold power-off loses the HYM8563's time, so after a cold start MIND depends on timed and its NTP servers. Before each boot from Ubuntu, the RTC is written from chrony's clock.
  - In this boot the RTC seeded the clock at 14.7 s.
  - timed set it at 16.2 s: 4 of 4 servers agreed, offset +489 ms.
- `--trial` and the Live agent do not fit together. The agent refused to run on a trial boot (`TRIAL IDENTITY REFUSED: NO KEPT AGENT ID`) and restarted every 31 s, so no heartbeat reached the server.
  - init restarted the board about 10.5 min after READY, as its 600 s rule says. Ubuntu was back at 10:49:15 without any reboot command.
  - The logs came over the effector485 cable.
- Ubuntu after the return read 40–48 °C with the same calibration words. The original MIND image was restored and read back.

## Related

- [100004-DRV-0147](100004-DRV-0147-sunxi-ths-the-h616s-thermal-sensors.md) and [100004-KRN-0371](100004-KRN-0371-the-zero-3s-thermal-sensor-in-init.md): the driver and binding this extends (branch `agy/100004-KRN-0371-ths-in-init`).
- [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md), [bring-up record](../docs/boards/orangepi4pro-a733-bringup.md).
- Vendor reference (GPL-2.0, read): `orangepi-xunlong/linux-orangepi` at 3de7a14a69f9, `bsp/drivers/thermal/sunxi_thermal.c` (SHA-256 c1adee60…2efb), `bsp/drivers/clk/sunxi-ng/ccu-sun60iw2.c`, `ccu-sun60iw2-cpupll.c`, `bsp/drivers/sid/sunxi-sid.c`.
