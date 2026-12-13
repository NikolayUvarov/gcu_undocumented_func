# 100004-MOB-0016 — The boards' clock, so that a release over the cable or the network applies

**Type:** integration (a board, the updater's clock) · **Owner:** `MOB` · **Priority:** P1 · **Status:** in progress (2026-12-13: the H5's time after timed and a network release confirmed on exact main; a release over the cable left) · **Blocked by:** paired H5/Zero 3 time-and-update evidence; no pending RTC/init/NET landing · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md) · **Constitution:** MC-9.5, MC-12.1

## Status reconciliation — 2026-12-11

RTC support landed in `ac888fa68`; KRN-0312 and NET-0104 are in main
(`0dd94cb86`, round 197). Networking is no longer absent on either board.
[LNK-0056's resolution](../issues-done/100004-LNK-0056-the-time-servers-on-a-boards-card.done)
records the Zero 3's empty RTC, agreement of two plain servers, the first
clock set and the pinned TLS connection on 2026-11-30. This does not by
itself supply the task's paired H5/Zero 3 time and cable-update record.
The RTC source/retention and first-time trust limits remain unchanged.

Checked against main `3621ddd96` and the landing records. Dated progress
below describes its original configuration; see the [status audit](../issues-audit/2026-12-11-board-task-status-audit.md).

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
- ~~`date set` over the link is a line the shell asks its window about~~ (corrected 2026-11-30: the link's client, in the developer mode or the owner's `link-console` mode, gets `date set` at once, `shell/src/clients.rs` and `tests/shell_host.rs`; it is a program's client that is asked in the window). It still needs `rtc` running, which it is not.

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
  across a month, a year and both Februaries; the H5's LEAP bit set right after a year's end, not by a read in the day's
  last minute or while DATE's bit is set, and a clock no read set right skipping 29 February; a time past either
  register's range refused with nothing written; no time without the mark, after a power cycle, or for values no date
  has; a read at midnight of one second. A mutation of each check fails a test.
  `rtc` builds for x86-64 and aarch64. Not started by `init` and not seen on a board (MC-12.1).

**Step 1b, made (2026-11-30): with no device, a clock in memory** (`rtc/src/memory.rs`). Asked by the session that runs
the boards, after the Zero 3's Effector agent (card of `fast-test` 9ec691a06) got DHCP and then failed every handshake with
`HANDSHAKE WITH hesere.uz FAILED: FailedToGetCurrentTime`, `time` answering `TIME: --:--:--`.
- **What it does:** started with no capability in `SLOT_DEV0` (neither CMOS ports nor an MMIO page), `rtc` logs `[RTC] NO
  CLOCK DEVICE: A CLOCK IN MEMORY, NONE UNTIL TIMED OR DATE SET SETS IT, LOST AT A RESTART` and answers none until a set;
  a set takes the time as of the monotonic clock's reading then, and each reading counts on from it, to 2099-12-31. The
  time is lost when the machine restarts, and when `rtc` restarts. x86's CMOS ports and a PL031 or Allwinner page are
  driven as before (the choice is by the capability's kind).
- **What it gives:** TLS, the updater and `timed`'s floor checks work on any board once something sets the time, before
  `init` lends the RTC's node, and on a board with no RTC at all.
- **What it does not:** the time does not survive the trial boot of an update (step 4), which the Allwinner RTC keeps
  across a restart; so it stands beside step 2, not in its place.
- **Whose:** `rtc` is in no track's directories in TRACKS.md (its changes were `KRN`'s, 211-KRN-0051, `APP`'s, 000-APP-0099,
  and the porting issue 202's), so it is changed here for this task. Starting `rtc` with no device is `init`'s, `KRN`'s
  (below): today `init` says `rtc NOT STARTED: NO DEVICE` and starts nothing.
- **Tested:** `tests/sunxi_rtc_host.rs`, `a_clock_in_memory_without_a_device`: none before a set, the time counted on across
  midnight and a year, a reading taken before the set, a set out of range refused and the time kept, nothing past 2099.

**The CI groups that run `rtc`,** on LEG9 with `scripts/ci_local.sh` and `MIND_SSHD`, at 0cd1dbc00 (steps 1 and 1b):
`build (x86)`, `host tests` (all of `scripts/host_tests.sh`), `build (x86 test programs)`, `x86: boot, display, shell,
memory, clock`, `x86: keys, shell, tools`, `x86: network, TLS and Effector`, `build (aarch64)`, `aarch64: programs, shell
and four CPUs`, `aarch64: the board from a device tree, under U-Boot`, `aarch64: network, TLS and Effector`: all pass;
`aarch64: boot and fault containment` passed at step 1's code. An earlier run of the aarch64 network group, at step 1's
code beside a second run, failed once in `static_setup_check` (netstack's `STATIC` line drained by the poll before it);
it passed in the run above, beside the x86 run. They show the CMOS and PL031 paths as before: QEMU has no Allwinner RTC, and always a device.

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
- **And on a board where no RTC node is found** (aarch64; x86 always lends the CMOS ports): start `rtc` with `SLOT_SERVICE`
  alone instead of `rtc NOT STARTED: NO DEVICE`, so that it keeps a clock in memory (step 1b). This is the smaller change
  and helps every board at once; the node is still wanted for the time across a restart.

**Asked of `NET` (2026-11-30): `timed` sets a clock that reads none.** Without a battery the boards' RTC holds no time
after a power-on, and `rtc` answers `now` and `date` with none until it is set (step 1). `timed`'s `round` then logs
`THE CLOCK CANNOT BE READ` and returns, every 10 s, so it never sets the clock: it reads the clock first to count its
samples from it. Asked: when the clock cannot be read, count the round's samples from the floor (a base of the floor at
that moment), so that the set is as a first set after boot: two servers that agree, never a time before the floor, the
step not bounded; and say so in the log. Until then, after a power-on only the owner's `date set` over the link's cable
can set the boards' clock, once `rtc` runs: the link's client gets it at once (`shell/src/clients.rs`).

**Step 3, the time servers a board's card needs** (2026-11-30; the two plain ones added the same day, below).
`scripts/build_and_write.sh` is not changed here (100004-LNK-0055 changes it for the boards' Effector policy); these
are the lines for the card's `netpolicy.txt`:

```
timed ptbtime1.ptb.de tcp 4460 4294967295
timed ptbtime1.ptb.de udp 123 4294967295
timed ntppool1.time.nl tcp 4460 4294967295
timed ntppool1.time.nl udp 123 4294967295
timed ptbtime2.ptb.de udp 123 4294967295
timed time.cloudflare.com udp 123 4294967295
```

- **What `timed` takes,** read in its code (`timed/src/main.rs`, `libmind/src/sntp.rs`, `netpolicy/src/main.rs`) and
  `docs/network/policy.md`:
  - host names, resolved by the broker when the grant is made, or once the network is up (111-NET-0074);
  - a TCP rule makes its address an NTS server (RFC 8915, 111-NET-0075), its certificate checked for the name against
    the image's roots (`third_party/roots/cacert.pem`, which holds ISRG's and SSL.com's);
  - **at least two servers that agree within a second** (`FEWER THAN 2 ANSWERS` otherwise), at most 4 in all, the NTS
    servers counted first (`SERVERS`; a plain one only in the room they leave); so one server, as `time.cloudflare.com`
    alone, never sets the clock;
  - an address with a UDP rule alone is a plain server (SNTP, no authentication); two NTS servers and two plain ones fill
    the four.
  - Each line's name resolves to one address, separately. An NTS-KE whose NTP server is not that same address on a UDP
    rule of the grant is refused (`THE GRANT DOES NOT REACH ITS NTP SERVER`), and one that names it by a host name too.
- **The servers,** each asked once from LEG9 on 2026-11-30 (a script of this session, not a test): NTS-KE over TLS 1.3,
  `ntske/1`, 8 cookies, no NTP server or port record (so the NTP server is the same address, port 123), one IPv4 address
  each: `ptbtime1.ptb.de` 192.53.103.108, `ptbtime2.ptb.de` 192.53.103.104 (PTB), `ntppool1.time.nl` 94.198.159.15
  (Let's Encrypt certificates). The plain ones, each asked once over SNTP the same way: `ptbtime2.ptb.de` (stratum 1) and
  `time.cloudflare.com` (stratum 3), within 0.03 s of LEG9's clock; as plain servers one address a line is enough. Not
  chosen for NTS:
  - `time.cloudflare.com` (the same NTS-KE, an SSL.com certificate) resolves to two addresses, 162.159.200.1 and
    162.159.200.123, so its `tcp 4460` line and its `udp 123` line can resolve to different ones, and its NTP be out of
    the grant; as a plain server that does not matter;
  - `nts.netnod.se` names its NTP server 194.58.206.197, port 4123, outside a grant made from its name.
- **What else the board needs:** the network with a DNS server from DHCP; `tls`, which needs random bytes (the card's
  seed, 100000-KRN-0279); `rtc` started for the RTC (step 2) and `timed` able to set a clock that reads none (`NET`'s
  part above). With the card read-only (no `mmc-write`), `timed`'s floor stays the build's commit time
  (`THE FLOOR WAS NOT STORED`).
- **Not tried** from MIND Core: `timed` has met only QEMU's test servers and chrony (111-NET-0075), never these servers.

**The first time after a power-on** (2026-11-30, from the Zero 3's `FailedToGetCurrentTime`). NTS cannot give it: its key
establishment is TLS, and TLS checks the server's certificate against the time, so with no time every NTS-KE fails as
the Effector agent's handshakes do. The first time must come from something that checks no certificate:
- **The owner's `date set` over the link's cable.** The link's client in the developer mode or the `link-console` mode
  gets it at once. It takes the shell's zone's time, UTC unless `data/clock.conf` names one.
  - *Its cost in security:* none from the network, as the cable is the owner's (the threat model's debug UART). The time
    is the host's, to the link's delay, and someone or something must send it after each power-on: the host's link tool
    could send its UTC when it connects, an `LNK` task not asked yet. No time when no cable is connected.
- **Plain NTP,** the two plain lines above beside the two NTS ones.
  - *Its cost in security:* the answers are not authenticated. Two servers that agree do not help against an attacker on
    the board's own path (its LAN, Wi-Fi or provider), who can answer for both. At the first set after a power-on such an
    attacker can put the clock anywhere from `timed`'s floor (the build's commit time) to 2099:
    - ahead, which makes releases and certificates expired (a denial of updates and TLS);
    - back to any time after the floor, which makes valid again a release or a certificate that expired since then.
  - After that set, NTS-KE has a time, and every 6 hours the two NTS servers count. Two plain answers can then tie them,
    so nothing is set (`AS MANY SERVERS AGREE ON ANOTHER TIME`), but not outvote both. A step of more than 24 hours needs
    every agreeing server to be NTS's.
- **Recommended for this testing stage** (the maintainer: works first, hardening later): **both.** The cable's `date set`
  where the cable is connected, as it is on the bench; the plain lines so that a board on the network alone gets a time.
  Both need `rtc` running (step 2, or step 1b's clock in memory); the plain lines need `timed` to set a clock that reads
  none as well (`NET`'s part above), the cable's `date set` does not.
- **Hardening later:** at the first set after a power-on, NTS-KE's certificate checked without its validity dates, as
  chrony's `nocerttimecheck` does, so that the plain lines can go (a `NET` task, `tls` and `timed`); or a battery on
  RTC-VIO, so that the Allwinner RTC keeps the time.


### Board run on the H5, 2026-12-13 (MC-12.1)

The H5's half, on release **202612130843**, exact `main` 7ffb81e37, installed through Effector (operation `20261213084400.337561922_001223`, slot B confirmed 40 s after ready) on the maintainer's Orange Pi Zero Plus 2 H5 with its expansion board and its card (U-Boot 2026.10 of Oct 05 2026, TF-A BL31 v2.15.0, SDHC MID 0x28 OEM "BE", 30535 MiB), Wi-Fi CoolNet2 on channel 8; console FTDI on LEG9 COM16 at 115200; system log `log:boot0110.log` and the console's capture in the bench's archive (`logs-2026-12-13/h5/`): the RTC held the time across the restart (`SET SINCE ITS POWER CAME`), `timed` set it (`SET 2026-12-13 08:54:12 (WAS 08:54:11, +305 MS), 4 OF 4 SERVERS AGREED, 1 BY NTS`), `time` showed 09:01:43 at uptime 488 s, and the release was confirmed after TLS to the Effector server. That release came over the network, not the cable; a release over the cable on the H5 is what is left of the H5's half.

## Related

[100004-MOB-0004](100004-MOB-0004-effector-to-the-boards-over-their-uart.md) (plan step 5: updates), 100004-LNK-0054 (`--mmc-write`, landing), [100000-KRN-0279](100000-KRN-0279-random-bytes-on-a-cpu-without-rndr.md) (random bytes, also for `timed`'s NTS and TLS).
