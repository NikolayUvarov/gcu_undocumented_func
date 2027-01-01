# 205-DRV-0200: the A733's radio serves a station started anew

**Type:** Bug (`aic8800`) · **Owner:** DRV · **Priority:** P2 · **Status:** in progress (2027-01-01) · **Blocked by:** — · **Roadmap:** H / 205 · **Constitution:** MC-5.2, MC-12.4

## Problem

`wlan` ended and was started again by `init` while the radio was joined (Orange Pi 4 Pro, 2026-12-31, RI30, at 5 GHz, `kill` in the middle of a download). For the rest of the boot there was no Wi-Fi:

- the new station's first call, the country's limits, was refused: `COUNTRY 00 FROM THE STATION: 38 LIMITS, 27 LISTEN-ONLY: REFUSED`;
- so was a country the user chose later, and then the user's own `wifi join`.

The radio was still joined for the station that had ended. The driver answered `busy` to `set-country` and to `join` while any link stood. Nobody was left to end that link: the new station does not know of it, so a `wifi leave` does not reach the radio either.

`wlanfm.wit` has `busy` for a scan or a join under way, not for a link that stands. `bcm_fmac` does as it says: it takes limits at any time, and a join ends the link before it.

## What changes

- **`set_country` ends a link or a join under way, then applies the limits.** The link's end is said as any other: a `link-down` of cause `left`. The station leaves its network at a new country anyway, so nothing else changes for it. During a scan it is still `busy`.
- **`join` ends a link that stands, then joins.** A join that is refused (an unknown network, a channel the country does not leave) leaves the link as it was.

## Acceptance criteria

- [x] Host test (`aic8800/src/radio/tests.rs`, `limits_that_come_while_joined_end_the_link_and_are_applied`): limits while joined and in the middle of a join; a join while joined; the keys taken out and the access point told before each; the new station's own join goes up. It fails on the driver before this change.
- [x] The A733 (2027-01-01, RI34, at 5 GHz): `wlan` killed twice in the middle of a download. Each time the new one's limits were applied (`COUNTRY 00 FROM THE STATION: 38 LIMITS, 27 LISTEN-ONLY: CHANNELS SET`), and the user's join had its gateway after 4.1 and 4.6 s, then 5116 and 5020 KiB/s down.

## What this does not do

A network that the user joined without `--remember` is known to nobody after `wlan` ends: its passphrase was never kept. The user joins again. A remembered one is the automatic join's.

## Related

[205-DRV-0141](../issues-done/205-DRV-0141-the-a733s-aic8800-wi-fi.done); [205-NET-0149](205-NET-0149-wlan-serves-the-frame-ring.md), whose board run found it; 100005-NET-0131 (the other way round: the radio's driver ends and the station goes on).
