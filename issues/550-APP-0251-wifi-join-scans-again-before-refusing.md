# 550-APP-0251 — `wifi join` scans up to three times before a network not heard is refused

**Type:** tools (`wifi`) · **Owner:** tools track (`APP`) · **Priority:** P1 · **Status:** open (2026-12-20) · **Blocked by:** — · **Main task:** [550](550-network-on-real-hardware.md) · **Roadmap:** track G · **Constitution:** MC-12.1, MC-12.3

**Asked by:** the mobile track (`MOB`), 2026-12-19, for the maintainer (`ALL/2026-12-19T1938Z-MOB-request-a-join-must-not-fail-on-one-missed-scan.md` on `internal-dev-messages`), item 1, for 205-DRV-0141. Item 2 (the same inside `wlan`, and a directed probe through `wlanfm`) is the network track's.

## Problem

- **Seen on the A733** (MOB's bench boots of 2026-12-19, aic8800 over `wlanfm` 1.1): `wifi join <the 2.4 GHz network> --passphrase-file …` failed five times in one boot and once in the next, exit 1 after the station's scan.
- **Why.** The radio's scans were passive. The boot's first scan heard 8 networks at 2.4 GHz, without the network; the next heard 19, with it.
- **`wifi join` scanned once** on `not-found` ([550-APP-0098](550-APP-0098-wifi-join-scans-when-not-heard.md)), so two misses in a row ended the join as REFUSED.
- **The maintainer's word** (2026-12-19, through MOB): a defect. A join rescans before REFUSED or NO ANSWER.

## Plan

1. On `not-found`, from the join's answer or from the link's `failed`, `wifi join` scans and asks again up to `SCANS` (3) times, `SCAN_GAP_MS` (3 s) apart, all within its `JOIN_MS` (60 s) from the first ask.
2. Each scan logs its line. The first keeps 550-APP-0098's words (the QEMU check reads them): `[WIFI] THE LAST SCAN DID NOT HEAR <name>: SCANNED, n ACCESS POINTS, IT AMONG THEM | NOT IT`. The next: `[WIFI] NOT HEARD YET <name>: SCAN k OF 3, n ACCESS POINTS, …`.
3. Still not heard after three: REFUSED with the station's reason, as before.
4. The interactive list is unchanged: Enter on a row joins what a scan heard, and `r` scans again.

## Acceptance criteria

- [x] Host tests (`tests/wifi_host.rs`): a network heard only by the first, second or third scan is joined, with one line per scan, whether the station refuses at once or fails the join in `status`; one heard by none is refused after exactly three scans and never a fourth; a join's wait stays within 60 s.
- [x] QEMU: the network suite's `wifi join` checks still pass (550-APP-0098's line at start).
- [ ] On the A733 with aic8800, MOB's board run: a join that a first scan missed is joined. MOB's, by 205-DRV-0141.

## Related

- [550-APP-0098](550-APP-0098-wifi-join-scans-when-not-heard.md): the one scan this extends.
- [550-APP-0078](550-APP-0078-wifi-join-without-a-screen.md): `wifi join` without a screen.
- 205-DRV-0141 (MOB): the A733's Wi-Fi.

## Progress

2026-12-20: plan items 1 to 3 in `wifi/src/headless.rs` (`join`, `again`, `scan`; `SCANS`, `SCAN_GAP_MS`).
- One deadline: `JOIN_MS` counts from the first ask, so the scans and their pauses fall within the minute. Before, a late `not-found` started the minute again.
- **Host tests:** `tests/wifi_host.rs` 21 pass on this cloud container (x86-64 Linux host, `rustc --edition=2021 -C debug-assertions=on --test`).
  - The new `a_join_scans_again_up_to_three_times_before_it_is_refused` uses a stand-in whose scans leave the network out until scan 1, 2, 3 or never, refusing the join at once or failing it in `status`.
  - The one with no such network checks three scans 3 s apart and the refusal.
- `wifi`'s screen and `main.rs` are not touched: MOB's 100005-MOB-0085 changes them on its branch.

2026-12-20, QEMU:
- **The slow-radio check reads every scan line.** It read only 550-APP-0098's first line. It now reads every scan line the join wrote and asks that the last one heard MIND-TEST (`tests/qemu_smoke.py`, `slow_radio_check`).
- **The `net` suite** (x86-64, TCG, 4 CPUs, this cloud container; the image of b710440c5, the suite of 813dacc5d, wlansim and its variants from `scripts/x86_fixtures.sh`): 49 checks, rc 0.
  - It includes `wifi join` without a screen (a file naming another network refused, a wrong passphrase refused, MIND-TEST joined), the remembered join, and the radio that answers late.
- **Not known from this run:** whether the late radio's join scanned at all. The suite keeps no log of that VM, and the check passes with no scan line as well as with scans.
- **The `shell` suite** on the same image: 24 checks, rc 0. Its `wifi` checks run with no station.
