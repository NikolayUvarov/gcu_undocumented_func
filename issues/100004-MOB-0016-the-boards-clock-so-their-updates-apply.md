# 100004-MOB-0016 — The boards' clock, so that a release over the cable or the network applies

**Type:** integration (a board, the updater's clock) · **Owner:** `MOB` · **Priority:** P1 · **Status:** in progress (2026-11-30: step 1 on `claude/100004-MOB-0016-allwinner-rtc`, host-tested) · **Blocked by:** the network on the boards (the H5's Wi-Fi and the Zero 3's Ethernet, both in work on their branches); `KRN` for `init`'s part (step 2, asked below); `NET` for `timed` on a clock that reads none (asked below) · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md) · **Constitution:** MC-9.5, MC-12.1

## Problem

On 2026-11-29 the H5 ran a card with slots and `mmc-write`, written from `fast-test` 493fb43a9. A release was sent to it over the cable: `link_update.py COM16 --arch aarch64`, built from `claude/211-DRV-0119-set-address-settles` 8a0466396, version 202611292005.
- **What went over:** all 112 files, in 3277 s at 115200.
- **The updater's answer:**
  - `THE CABLE'S data/link/rel: A NEW TIMESTAMP OF CHANNEL stable`;
  - then `KEY FILE VERSION 1 EXPIRED` and `CHECK: REFUSED: Expired`.

**Why:** the updater judges every expiry by `mind::rtc::unix_time()`, and `plan::expired` takes no clock as expired: `EXPIRED AT …, OR THE CLOCK CANNOT BE READ`. That is on purpose, since without a clock an old signed release could be replayed. It is not to be weakened. The boards have no clock:
- `[INIT] rtc NOT STARTED: NO DEVICE`;
- `TIME: --:--:--`;
- `timed` starts only with a network grant;
- `date set` over the link is a line the shell asks its window about, and the boards have no window.

So no release applies on a board, over the cable or otherwise.

## Plan

1. **The SoC's RTC in `rtc`,** beside the CMOS and the PL031: `allwinner,sun6i-a31-rtc` on the H5 and the A64, the H616's own on the Zero 3. The date and time registers, as the user manuals name them. With no battery it loses the time at power-off but keeps it across a reboot.
2. **`init` starts `rtc` for that node,** with its page. That is `KRN`'s part, to be asked.
3. **The time from the network:** `timed` (NTP or NTS) with the network policy's time server, once the board has a network.
4. **On each board** (MC-12.1): the clock set by `timed`, then a release over the cable applied on trial and confirmed. The release goes into slot B, the board restarts there, the updater says `SLOT B CONFIRMED ON THE DISK`, and the clock is kept across the restart.

## Acceptance criteria

- [x] Host case of the Allwinner RTC's registers (read, set, the date across a month and a year): `tests/sunxi_rtc_host.rs` (2026-11-30, below).
- [ ] On the H5 and the Zero 3: `time` shows the date after `timed`, and a release over the cable applies and is confirmed.

## Progress (2026-11-30)

**Step 1, made** on `claude/100004-MOB-0016-allwinner-rtc`: `rtc/src/sunxi.rs`, and `rtc/src/main.rs` choosing it.
- **The nodes,** as U-Boot v2026.10 builds the cards' trees (`scripts/board_uboot.sh`'s sources) and as Linux v6.12's trees in
  `tests/data/fdt/` give them, the same in both. The plan's `allwinner,sun6i-a31-rtc` is not the H5's: the A64's tree
  names `allwinner,sun50i-a64-rtc` (then `-h3-rtc`), whose manual was not read, so the A64 is not driven.

  | Board | Node (its first compatible) | Registers | Its page | In the kernel's table |
  |---|---|---|---|---|
  | Zero Plus 2 (H5) | `allwinner,sun50i-h5-rtc` (`sunxi-h3-h5.dtsi`'s `rtc@1f00000`, `sun50i-h5.dtsi`'s compatible) | 0x01F00000, 0x400 | shared: `allwinner,sun8i-h3-r-intc` at 0x01F00C00 | node 22 of 35 |
  | Zero 3 (H618) | `allwinner,sun50i-h616-rtc` (`sun50i-h616.dtsi`'s `rtc@7000000`; the Zero 3's tree includes it) | 0x07000000, 0x400, SPI 104 | its own (`r_ccu` starts at 0x07010000) | node 18 of 23 |

- **The registers,** from the user manuals' RTC chapters (H5 rev. 1.0, 4.8; H616 rev. 1.0, 3.13), the same offsets on both:
  - `LOSC_CTRL_REG` (0x00): bit 8 `RTC_HHMMSS_ACCE` and bit 7 `RTC_YYMMDD_ACCE` (H616: `RTC_DAY_ACCE`), set by a write to
    the time or the date until it reaches the counter; while one is set its register "cannot be written". The H5's bit 0,
    `LOSC_SRC_SEL`: 0 at power-on, the internal 16 MHz RC /32/N; 1 the external 32768 Hz oscillator (key 0x16AA to write).
    The H616's manual names those bits reserved.
  - `RTC_YY_MM_DD_REG` (0x10, H5): day 4:0, month 11:8, year 21:16 (0–63, no base named), `LEAP` bit 22, which "can not
    set by hardware" and which software sets. `RTC_DAY_REG` (0x10, H616): a count of days, 15:0, no epoch named.
  - `RTC_HH_MM_SS_REG` (0x14): second 5:0, minute 13:8, hour 20:16; on the H5 the week day 31:29 (Monday 0).
  - `GP_DATA_REG7` (0x11C): 0 at power-on, kept while RTC-VIO holds (H5: above 1.0 V, H616: 0.7 V), as the counters are.
  - Both counters are undefined ("UDF") at power-on.
- **What `rtc` does** with a node's compatible string among its arguments (`init` gives none today, so a PL031 is as before):
  - **Reads** the date, the time and the date again, so both are of one second; a value no date or time has is none.
  - **Sets** the time, then the date, each once its access bit is clear, then waits until the counters read the time it
    was given (within 3 s, the manuals giving a write a second); a bit that stays set, or counters that do not take the
    time, refuse the set (`unavailable`), and a time past the registers' range is `invalid`.
  - **The range and the epochs** (the manuals name none): the H616's days from 1970-01-01, as Linux's and Allwinner's
    drivers count them, to 2099-12-31, the end of `rtc.wit`'s range; the H5's year from 2000, so 2000 to 2063 (Linux's
    driver counts from 1970, which would leave 2033).
  - **The H5's LEAP bit,** which its hardware keeps across a year's end: set on each set, and written again for the year
    read on any read before 29 February, outside the day's last minute, while DATE's access bit is clear (a read never
    waits), so the next February has its right length.
  - **No time until it is set after the power came.** A set clears the mark in `GP_DATA_REG7` first and writes it
    (`0x4D494E44`) last; without it every reading is none. So the counters' undefined power-on values (the H616's count
    reads as a date of 2000–2099 for more than half of them), or a time Linux set with its other year base, are never
    taken as the time, and the updater goes on refusing every release until `timed` or `date set` sets the clock.
  - **The 32 kHz source** is as U-Boot left it: U-Boot v2026.10 and TF-A v2.15.0 write none of the RTC's registers (their
    sources only define its base), so the H5 counts from the internal RC (about 31 kHz, not 32768 Hz: it drifts between
    `timed`'s sets) unless a later step selects the crystal the SoC's tree names; the H616 from its power-on source, the
    internal RC its manual calls not accurate. `rtc` does not change it, and logs `LOSC_CTRL_REG` and N at its start:
    `[RTC] allwinner,sun50i-h5-rtc: ITS 32 KHZ FROM THE INTERNAL 16 MHZ RC /32/N, NOT ACCURATE (LOSC_CTRL 0x…, N-1 15),
    AS U-BOOT LEFT IT; WITHOUT A BATTERY THE TIME IS LOST AT POWER-OFF, KEPT ACROSS A RESTART`, then whether it holds a
    time.
  - Neither board has a battery on RTC-VIO: the time is lost at power-off and kept across a restart.
- **Tested** (this machine, `rustc --edition=2021 --test`): `tests/sunxi_rtc_host.rs`, 8 tests against a model of the
  registers written from the manuals (each access bit, a write ignored while it is set, a write landing later, the counters'
  month, year and LEAP rules), pass: the manuals' own example decoded; set through the access bits and read back; the date
  across a month, a year and both Februaries; the H5's LEAP bit set right after a year's end, not by a read in the day's last
  minute or while DATE's bit is set, and a clock no read set right skipping 29 February; a time past either register's range refused with nothing written; no time without the mark, after a
  power cycle, or for values no date has; a read at midnight of one second. A mutation of each check fails a test.
  `rtc` builds for x86-64 and aarch64. Not started by `init` and not seen on a board (MC-12.1).

**Step 2, asked of `KRN` (2026-11-30): `init` starts `rtc` for the Allwinner RTC's node.** `init` is `KRN`'s, so this
issue does not change it.
- **The node:** in `hardware::platform_nodes`, the first node whose first compatible string is `allwinner,sun50i-h5-rtc`
  (the Zero Plus 2: 0x01F00000, 0x400; node 22 of 35 in Linux v6.12's tree) or `allwinner,sun50i-h616-rtc` (the Zero 3:
  0x07000000, 0x400, SPI 104; node 18 of 23), kept with its string as `Nodes::mmc` keeps its own. `arm,pl031` stays as it
  is. Both are well inside `PLATFORM_NODES_MAX`.
- **The page,** its first register range:
  - the Zero 3's is the RTC's alone (`r_ccu` starts at 0x07010000): `PLATFORM_MMIO`;
  - the H5's page 0x01F00000 holds `allwinner,sun8i-h3-r-intc` at 0x01F00C00 as well, so `PLATFORM_MMIO` refuses it
    (`NOT LENT: ITS PAGES AT 0x1F00000 HOLD NODE 23'S REGISTERS`). It needs `PLATFORM_MMIO_WITH_SHARERS` (ABI 41), with the
    R_INTC accepted as an RTC's sharer as `-ohci` and `-usb-phy` are an EHCI's: nothing in MIND Core drives the R_INTC,
    and `rtc` touches only 0x000 to 0x014 and 0x11C of the page.
- **What the kernel must not own there:** nothing it drives is in either page (the GIC, the console's UART at 0x01C28000
  or 0x05000000, the watchdog and the status LED are elsewhere), so `kernel_owns` refuses neither; the kernel must not read
  or write the RTC itself, as `rtc` alone holds it.
- **The slots `rtc` expects:** `SLOT_SERVICE` (its endpoint, `ALL`) and `SLOT_DEV0` (the node's page, `CAP_KIND_MMIO`), and
  as its argument the node's first compatible string, as `sunxi_mmc` gets its own. No line, no DMA, nothing else. On an
  MMIO slot without an argument `rtc` drives a PL031, as now.
- **On the board's log:** `[INIT] PLATFORM NODES: …, RTC <n>`, then `[RTC] allwinner,sun50i-…-rtc: ITS 32 KHZ FROM …`, and
  after a power-on `[RTC] IT HOLDS NO TIME SET SINCE ITS POWER CAME: EVERY READING NONE UNTIL TIMED OR DATE SET SETS IT`.
- **Its tests:** `tests/nodes_host.rs` with both boards' RTC nodes and the H5's sharer; the PL031 path unchanged in QEMU
  (`aarch64: the board from a device tree, under U-Boot`).

**Asked of `NET` (2026-11-30): `timed` sets a clock that reads none.** Without a battery the boards' RTC holds no time
after a power-on, and `rtc` answers `now` and `date` with none until it is set (step 1). `timed`'s `round` then logs
`THE CLOCK CANNOT BE READ` and returns, every 10 s, so it never sets the clock: it reads the clock first to count its
samples from it. Asked: when the clock cannot be read, count the round's samples from the floor (a base of the floor at
that moment), so that the set is as a first set after boot: two servers that agree, never a time before the floor, the
step not bounded; and say so in the log. Until then nothing sets the boards' clock after a power-on: `date set` over the
link is a line the shell asks its window about, and the boards have no window.

## Related

[100004-MOB-0004](100004-MOB-0004-effector-to-the-boards-over-their-uart.md) (plan step 5: updates), 100004-LNK-0054 (`--mmc-write`, landing), [100000-KRN-0279](100000-KRN-0279-random-bytes-on-a-cpu-without-rndr.md) (random bytes, also for `timed`'s NTS and TLS).
