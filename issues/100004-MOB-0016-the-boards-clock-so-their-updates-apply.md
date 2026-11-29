# 100004-MOB-0016 — The boards' clock, so that a release over the cable or the network applies

**Type:** integration (a board, the updater's clock) · **Owner:** `MOB` · **Priority:** P1 · **Status:** open (2026-11-30) · **Blocked by:** the network on the boards (the H5's Wi-Fi and the Zero 3's Ethernet, both in work on their branches); `KRN` for `init`'s part · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md) · **Constitution:** MC-9.5, MC-12.1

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

- [ ] Host case of the Allwinner RTC's registers (read, set, the date across a month and a year).
- [ ] On the H5 and the Zero 3: `time` shows the date after `timed`, and a release over the cable applies and is confirmed.

## Related

[100004-MOB-0004](100004-MOB-0004-effector-to-the-boards-over-their-uart.md) (plan step 5: updates), 100004-LNK-0054 (`--mmc-write`, landing), [100000-KRN-0279](100000-KRN-0279-random-bytes-on-a-cpu-without-rndr.md) (random bytes, also for `timed`'s NTS and TLS).
