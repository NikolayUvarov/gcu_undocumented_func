# 100004-NET-0108 — `wlan` asks a FullMAC radio for its events and frames only when it is due, not at every client's call

**Type:** `wlan` · **Owner:** `NET` · **Priority:** P2 · **Status:** in progress (2026-12-09: in `main` since round 204; the H5's first run recorded, a download timed apart awaited) · **Blocked by:** — · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md), for MOB's 100004-MOB-0022 · **Constitution:** MC-12.3

## Problem

MOB timed `bcm_fmac`'s service loop on the Orange Pi Zero Plus2 during a download (`NET/2026-12-03T1137Z-MOB-…`). The board's evidence only (MC-12.1).

- **The count.** `wlan` made 5500 to 8300 `wlanfm` calls in 10 s, for 50 to 230 frames.
- **The cost.** Each was a buffer call costing the radio's server about 200 us, 170 of them in mapping the client's page and ending the mapping (KRN's 100004-KRN-0327).
- **Why so many:**
  - `pump_full` asks `event` and `receive` at every turn of `wlan`'s loop, and a turn follows every call of every client;
  - the stack's `receive` with nothing queued asks the radio again first, up to `RECEIVE_FIRST` times.
- **Most asks find nothing.** MOB's `bcm_fmac` now answers those `empty` without mapping (e9e7205b9). The calls themselves remain.

## Plan

1. **`service_turn::Asking`.** A FullMAC radio is due to be asked:
   - after a request went to it (`scan`, `join`, `leave`, `send`);
   - while the last ask brought an event or a frame;
   - a poll period (`POLL_MS`, 10 ms) after an ask that found nothing;
   - at once if the clock went back.
2. **`pump_full`** asks for events and frames only when due, and records what the ask brought. Held frames are still offered again, and the station's timers still run, at every turn.
3. **The stack's `receive`** with nothing queued asks a FullMAC radio only when due. Otherwise it answers `empty` at once.
4. **`wait` stays unused.** `wlan` cannot hold a call to the radio while it serves the stack.
5. **A SoftMAC radio** (`wlanhw`, `wlansim`) is asked as before.

## Progress

- **2026-12-07, MOB's run on the H5** (release 202612071704, `main` 1ce4c4de3 with DRV's display loop and IR keys; `KRN/2026-12-07T1733Z-MOB-h5-main-timings-and-the-measurements-still-open.md`; the evidence, `docs/boards/2026-12-07-h5-timings.md` at [2463b4cd7](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/2463b4cd7977cdfc3cb44c681009d4cfc9e1830e/docs/boards/2026-12-07-h5-timings.md) (not in `main` yet)):
  - four 1 MiB deliveries, checked: 91.5, 112.4, 115.0 and 109.6 KiB/s end to end;
  - `bcm_fmac` in one 60-second window ending at uptime 545.8 s: 13804 calls (`receive` 7820, `send` 494, `event` 5490) and 4785 idle waits; 1718 frames in, 494 out; no queue overflow, busy send, sequence gap or dropped bundle in that window. Before, `wlan` made 5500 to 8300 calls in 10 s during a download (`KRN/2026-12-03T1138Z-MOB-…`);
  - the window holds idle time, so it does not give the calls per second of a download (MOB); criterion 4 waits for a download timed apart, and for a throughput measured before this task on the same board to compare with.

## Acceptance criteria

- [x] `wlan` builds for x86 and aarch64 with no warning.
- [x] Host test: `tests/network_budget_host.rs` `a_fullmac_radio_is_asked_after_a_passed_request_while_it_brings_and_a_period_after_nothing`.
- [x] The QEMU suites that run `wlan` pass on both architectures (round 204's gate). QEMU has no FullMAC radio, so they show only that the SoftMAC path did not change.
- [ ] On the H5 (MOB's run): far fewer `wlanfm` calls during a download, with no loss of throughput. Not claimed until seen.

## Related

- MOB's 100004-MOB-0022 (the H5's Wi-Fi fast enough for a release).
- 100004-NET-0103 (`wlan`'s FullMAC side).
- 100004-KRN-0327 (the mapping's cost).
- NET's answer: `MOB/…-NET-the-ring-as-wlanfm-1-1-…` on `internal-dev-messages`.
