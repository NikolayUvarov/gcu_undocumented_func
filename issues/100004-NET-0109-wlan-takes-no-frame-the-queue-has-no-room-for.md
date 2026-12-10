# 100004-NET-0109 — `wlan` takes no frame from a FullMAC radio that the station's queue has no room for

**Type:** `wlan` · **Owner:** `NET` · **Priority:** P1 · **Status:** in progress (2026-12-09: in `main` since round 210; the H5 run waits) · **Blocked by:** — · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md), for MOB's 100004-MOB-0022 · **Constitution:** MC-2.5, MC-12.3

## Problem

MOB's request of 2026-12-08 (`requests-NET.md`, "H5 no-ring receive draining under the card budget", its source follow-up; `NET/2026-12-08T0528Z-MOB-…`):

- `full_frame` took the radio's frame (`wlanfm::receive`) before the station's 32-frame queue could refuse it. A full queue then dropped it and counted it in `wlan`'s own `dropped`, whatever the radio's counters said.
- `netstack` skips a card that spent its budget (2000 ms in 5 s), and `wlan` went on draining the radio meanwhile. On the H5 during a 33 MB download, netstack skipped 1212 and then 1887 visits, and a TCP receive paused for 7.8 s.
- No counter showed the station's drops: the H5's shell has no card client, and the stack's counters leave them out.

Whether the H5's queue actually overflowed is not measured yet.

## Plan

1. **No frame without room.** `service_turn::Room` stops `full_frame` before it asks the radio while the queue is full, so the frame waits in the radio and under its flow control. The radio's events, held frames, the station's timers and the clients go on at every turn.
2. **Due again at once.** A turn stopped by a full queue counts as one that brought something (`Asking`), so the radio is asked as soon as the stack takes a frame, not a poll period later.
3. **The minute's line.** Once a minute when frames came: `[WLAN] A MINUTE OF THE STATION'S FRAMES: n RECEIVED, n DROPPED, n STOPS FOR A FULL QUEUE, AT MOST n OF 32 QUEUED`, as deltas over the minute.
4. **A SoftMAC radio** is read as before: its frames carry the station's management and keys, which a stop would hold back.
5. **Not in this task:** how `netstack` charges a card's visit (the whole visit, `wlan`'s waits included), and the frame ring. Both are named in MOB's request; this task removes the drop only.

## Acceptance criteria

- [x] `wlan` builds for x86 and aarch64 with no warning.
- [x] Host test `tests/network_budget_host.rs` `a_full_station_queue_takes_no_frame_from_the_radio_and_draining_resumes_when_the_stack_takes_one`:
  - a paused stack;
  - 50 frames in the radio;
  - 32 queued, 18 left in the radio and none lost;
  - the radio's events asked at every turn;
  - eight taken at the next turn after the stack takes ten.
- [x] The QEMU suites that run `wlan` pass on both architectures (the landing gate): round 210 (`main` fbd33f86bb35), whose gate passed all 52 groups on both architectures on candidate ad5529d028ba (`x86: the window manager` passed when run again alone on x32-128, after a 12 s wait for `wm` ran out on its second lane while the machine's load was 37 on 32 threads). QEMU has no FullMAC radio, so they show only that the SoftMAC path did not change.
- [ ] On the H5 (MOB's run): the minute's line during a long download, with 0 dropped. Not claimed until seen.

## Progress

2026-12-09, on `claude/100004-NET-0109-no-frame-taken-without-room`:
- the plan's points 1 to 3 are made;
- `tests/network_budget` passed: 28 and 5 tests, the new one among the 28.
- **Checked on one merge** with 100004-KRN-0332, 0334 and 801-KRN-0333 over `main` 29834c8fd (`claude/KRN-check-0332-0334`, e70365968):
  - built for x86 and aarch64 in this session's container, `wlan` with no warning;
  - through Effector, `x86: network, TLS and Effector` (acc-2) and `aarch64: network, TLS and Effector` (acc-1) passed, the stand-in radio `wlansim` joined;
  - the SoftMAC path did not change; QEMU has no FullMAC radio.

## Related

- [100004-NET-0108](100004-NET-0108-wlan-asks-a-fullmac-radio-only-when-due.md): when the radio is asked.
- [100004-MOB-0022](100004-MOB-0022-the-h5s-wi-fi-fast-enough-for-a-release.md): the H5's Wi-Fi.
