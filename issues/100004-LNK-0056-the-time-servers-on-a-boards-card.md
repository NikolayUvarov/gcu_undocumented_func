# 100004-LNK-0056 — The time servers on a board's card that joins Effector

**Type:** writer (`scripts/build_and_write.sh`) · **Owner:** `LNK` · **Priority:** P1 · **Status:** in progress (2026-11-30) · **Blocked by:** — · **Roadmap:** the boards (100004), Effector on them · **Constitution:** MC-12.1, MC-12.3

## Problem

A board has no battery, so its clock is lost at every power-off. On 2026-11-30 the Zero 3 came up from a card written with `--effector-from` (100004-LNK-0055): its agent started and DHCP gave it an address, but every TLS handshake to the server failed with `FailedToGetCurrentTime`. The updater refuses every release for the same reason.

The time now comes from two places:
- `rtc` runs on the boards: on the RTC node, or as a clock in memory (100004-MOB-0016, 100004-KRN-0312);
- `timed` sets a clock that reads none from the first round (100004-NET-0104).

But `timed` starts only when the network policy names a time server, and `--effector-from` put only the agent's `effector` lines on the card.

## Plan

- `--effector-from` also adds the six time-server lines that 100004-MOB-0016 chose and checked against `timed`'s code to the card's `netpolicy.txt`:
  - two NTS servers (ptbtime1.ptb.de, ntppool1.time.nl);
  - four plain NTP ones (both of those, ptbtime2.ptb.de, time.cloudflare.com).
- The lines are kept in the script (`BOARD_TIME_LINES`).
- **Security:** the plain ones give the first time, because NTS-KE's certificate needs a clock. Anyone on the board's path can therefore move that first time. That is accepted while the boards are tested; the trade-off is written in 100004-MOB-0016 and the threat models.

## Acceptance criteria

- [x] `--effector-from` puts the six `timed` lines into the card's `netpolicy.txt` beside the image's and the agent's, without doubles, read back (`tests/build_and_write_args_test.py`).
- [ ] On the Zero 3, from a card written so on a tree with 100004-KRN-0312 and 100004-NET-0104:
  - `timed` sets the clock;
  - TLS to the server succeeds;
  - the agent's `CONNECTED` line appears.

## Related

[100004-LNK-0055](100004-LNK-0055-a-boards-card-joins-effector.md) (the option), 100004-MOB-0016 (the boards' clock, the lines and their trade-off), 100004-KRN-0312 (`init` starts `rtc`), 100004-NET-0104 (`timed` on a clock that reads none), `docs/write-disk.md` section 5.
