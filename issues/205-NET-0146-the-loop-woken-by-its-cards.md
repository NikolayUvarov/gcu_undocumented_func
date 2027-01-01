# 205-NET-0146 — The network stack and `wlan` are woken by their cards, not only by a look every 10 ms

**Type:** improvement (`netstack`, `wlan`, `virtio_net`, `rtl8168`, `a733_gmac`, `libmind`) · **Owner:** `NET` (numbered by it, written by `DRV`: `DRV/2026-12-31T1731Z-NET-two-waits-and-the-discover-yes.md` on `internal-dev-messages`) · **Priority:** P2 · **Status:** in progress (2026-12-31) · **Blocked by:** — · **Roadmap:** 205, 100 · **Constitution:** MC-6.4, MC-12.1, MC-12.3

## Problem

A frame that comes while the machine is idle waits for a look, twice for a FullMAC radio:

- `netstack` waits up to `POLL_MS`, 10 ms, for a client and only then reads its cards.
- `wlan` asks a FullMAC radio for events and frames 10 ms after an ask that found nothing (100004-NET-0108).
- The drivers' `wait` calls of `net.wit` and `wlanfm.wit`, answered when a frame is there, were used by nothing. `virtio_net`, `rtl8168` and `a733_gmac` left the frames they had put into the stack's shared ring out of it.

**Measured** on the Orange Pi 4 Pro (A733) on 2026-12-31, the gateway pinged with 1400 bytes one after another, 18 s a round, in ms a ping:

| Image | Wired | 5 GHz | 2.4 GHz |
|---|---|---|---|
| The services as in `main`; wired: BT6, wireless: RI1 | about 8 | 13.8 to 16.3 | 16.7 and 17.4 |
| Both look every 1 ms for 50 ms after a frame (RI2) | 3.0 to 3.1 | 7.6 to 8.4 | 11.6 to 13.4 |
| A thread holds each `wait` (RI4, this change's prototype) | 2.0 | 6.5 to 6.6 | 10.2 |
| Its first form, the radio's bus at 25 MHz (RI8) | 2.05 | not joined there | 9.2, 11.3, 9.6; 11.4, 10.7 |
| Its first form, the radio's bus at 50 MHz (RI10 and RI11, 205-DRV-0193) | 2.0 | 5.6, 5.3, 7.7; 5.8, 5.9, 5.5 | 12.2, 9.8; 12.5 |
| The same, `netstack` keeping the thread while busy (RI13) | 2.0 | 7.5, 4.9, 4.8 | 12.9 |

These means say less than they seem to: the air differs from round to round. RI8 joined the network's 2.4 GHz access point (channel 8) in all its rounds; this table had three of them under 5 GHz until the channels were read from the logs. From RI1 on, the radio's driver runs by its interrupt (205-DRV-0192), and RI4 and the later ones have 000-KRN-0484 as well.

**The quickest of 50 pings** depends far less on the air. The median over the rounds whose times the logs show, in ms:

| Image | Wired | 5 GHz |
|---|---|---|
| No wake, as in `main` (RI7: the form of this change that never woke anything) | 5.5 | 11.4 |
| Both look every 1 ms (RI2) | 2.0 | 3.7 |
| The prototype, the radio's bus at 6 MHz (RI4) | 1.6 | 4.0 |
| This change at 25 MHz (RI8) | 1.4 | not joined there; 3.2 and 3.4 at 2.4 GHz |
| This change at 50 MHz (RI10, RI11, RI12, RI13) | 1.3 to 1.4 | 2.8 to 2.9 |

Under Ubuntu on the same board the quickest answer over 5 GHz took 1.6 ms. Shorter looks are not the way: RI2 spent the card's 2000 ms of 5 s, and passed over up to 3809 visits in a minute.

## Plan

NET's conditions are in the message named above.

1. **`mind::held_wait`** (`libmind/src/held_wait.rs`): one thread for each driver a service reads. It holds the driver's `wait`, then calls the service's own endpoint, then waits again. It carries no frame and decides nothing.
2. **Whose call it is.** The thread calls through a client with a badge of its own, which the service mints once from its endpoint and hands to nobody: `BADGE_LOOP` (0xFFFD) for `netstack`, `BADGE_WIFI_LOOP` for `wlan`. A request with that badge is a wake, any other is a client's. `wlan` held `CAP_BADGE` on its endpoint already; `init` now gives it to `netstack` too, by KRN's word (`DRV/2026-12-31T1950Z-NET-0146-accepted-by-a-badge.md`). It adds no authority: who receives on an endpoint can answer whatever it likes there. A flow grant's badge ends at 0xFFFC now. `init` and `netpolicy` could mint the badge as well, and both decide over the stack's clients anyway.
   - Two earlier forms knew the thread by the service's own PID. The first learned it over an endpoint of its own and never worked: `init` gives its services a quota of no endpoints. The A733 showed it on 2026-12-31 (RI7: no wake in either service, 7.7 ms a wired ping). The host tests could not, since they stood in for that call. The second, which the runs from RI8 on had, learned it by numbers answered to the first calls. NET proposed the badge instead.
3. **When it is answered.** `netstack` answers after the card's next visit. A card passed over because its budget is spent keeps its thread in the call. `wlan` answers after it asked the radio, and not while the stack's queue is full.
4. **No spinning.** A `wait` that fails is followed by 10 ms of sleep, and so are four wakes in a row that brought nothing. A card out of use, or a radio that is gone, has its thread parked on a word.
5. **A busy `netstack` keeps the thread,** in two cases. `wlan` does so in neither: it has nothing to gain from it that was measured (RI12 had the first: the quickest answers were the same as without, and the mean, 7.8 to 8.9 ms, is within what the air does).
   - **Its clients ask without a pause.** The loop reads its cards at each request, and a wake only costs. So a wake that comes within a millisecond of the loop's last turn, after two or more requests since the wake before it, is not answered yet. The loop then waits a millisecond at most for its next request. The first such wait in which none comes ends it, and the thread is let go.
   - **Frames go as a stream.** With one CPU a wake for each frame doubled what the stack spent on a download (below). So the loop counts each card's frames, received and sent, over 4 ms. From 8 on it keeps the thread and looks at the card itself every millisecond. If fewer than 10 went in such 4 ms, it was a talk and not a stream (a question and an answer at each look make 8): the thread is let go, and wakes are answered again for 100 ms.
6. **The drivers** count a ring that holds frames in `wait`, and answer it also for the frames a `kick` brought.
7. The look every 10 ms stays, for drivers whose `wait` does not answer. A longer look for the others is a task of its own.

## Acceptance criteria

- [x] Host tests: only a call with the loop's own badge is a wake; a service that may not badge its endpoint keeps to its period; a driver passed over is not asked for again; one out of use is not waited for; a failed `wait` keeps to the 10 ms; a busy loop keeps the thread until its clients stop; a stream keeps it and a talk does not; the frames of a long wait are no stream (`tests/held_wait_host.rs`, 11 tests; `the_thread_at_the_radios_wait_is_told_once_what_the_asks_brought`; `netring_host`).
- [x] QEMU x86-64: `netbench` before and after on one machine, with 4 CPUs and with 1 (below).
- [ ] QEMU x86-64 and aarch64: the gate's groups "network, TLS and Effector" and the communication clients; `slowradio`. So far on x86-64 with 4 CPUs, in a tree of this change with 500-ASR-0004's, 550-NET-0147, 0148 and trials of 205-NET-0149 and 0150 (2026-12-31): `net` whole (56 PASS; the download over SFTP skipped, no `sshd` on the host) and `slowradio` (3 PASS).
- [x] A driver stopped under a held `wait`, and the connection going on afterwards (`svckill`, 500-ASR-0020): QEMU x86-64, 4 CPUs, the same tree (2026-12-31).
- [x] The A733 with this change, not its prototype (2026-12-31, RI8, RI10, RI11 and RI13): the table above. Lost: none of 35350 wired pings, 7 of 28700 at 5 GHz, one of 15100 at 2.4 GHz. RI13's image then ran an hour at 2.4 GHz (RI14): 3 of 261400 lost, no visit passed over.
- [x] What an idle machine spends, before and after (below).

## What is paid for what

The details are in the two sections after this one.

| | Before | With this change |
|---|---|---|
| **Gained:** a frame's wait for the loop. An answer to a flood ping, one CPU, by the instruction clock, the mean of 300 | 9.9 to 10.0 ms | 0.8 to 0.9 ms |
| The A733's quickest answers, by wire and at 5 GHz | 5.5 and 11.4 ms | 1.3 to 1.4 and 2.8 to 2.9 ms |
| **Neither gained nor lost:** an idle machine, switches of every CPU a second over a minute, on 4 CPUs and on 1 | 672, 653; 565, 571 | 653, 652; 566 |
| **Paid:** 2 MiB down by a client that asks without a pause, one CPU, by the instruction clock | 550 ms | 706 ms, 28 % more |
| 2 MiB up, likewise | 1198 ms | 1431 ms, 19 % more |

An idle machine gains nothing that could be measured, since the look every 10 ms stays. NET looks at this again once 000-KRN-0490 to 0492, which make every call cheaper, are in (`DRV/2026-12-31T2333Z-NET-0151-0152-and-the-ring.md`).

## What it costs a busy loop

`netbench` asks without a pause while it waits, so a wake saves it nothing. This is the worst case, not the common one.

**Three rounds said the opposite.** The first measurement of this change, three rounds on LEG9 (TCG), had a download 13 to 20 % quicker than before. Ten rounds did not repeat it: runs of one build there differ by a factor of two.

**By the instruction clock** (`qemu -icount shift=2`, one CPU: the guest's time is its instructions, not the host's). 2 MiB each way and 500 UDP trips, 12 runs a build in turn, and 3 times 300 flood pings; medians, with the range. Runs that the host held up (more than 300 ms of the stack a MiB of download, with every build) are left out of the first two rows:

| | Before (550-NET-0147's tree) | A wake for each frame (7b933b3d60) | This change (9e0493e17e) |
|---|---|---|---|
| Download, ms, the first run of each start left out | 550 (549, 550) | 896 (750 to 920) | 706 (669 to 745) |
| The stack's CPU time a MiB down, ms | 106 (100 to 108) | 206 (168 to 213) | 154 (144 to 180) |
| Upload, ms, likewise | 1198 (1186 to 1229) | 1453 (1380 to 1504) | 1431 (1323 to 1453) |
| 500 UDP trips, ms | 1091 (1024 to 1595) | 1124 (1074 to 1253) | 1111 (1088 to 1132) |
| Flood ping: the least and the mean, µs | 571 to 3051; 9893 to 10037 | 530; 639 to 659 | 455 to 531; 790 to 860 |

So on one CPU a program that asks without a pause gets its download 28 % slower than before and its upload 19 %. Without the rule for streams it was 63 and 21 %; the upload hardly gains, as its frames come at about 6 in 4 ms, below the rule. What is had for that: an answer to a ping in 0.5 to 0.9 ms and not in 10.

**By the clock on the wall,** ten rounds of 8 MiB each way, before and after side by side, each on CPUs of its own that they changed every round; the median of the rounds' differences, and their range:

| | 1 CPU: before, now (medians of ten, ms) | difference | 4 CPUs: before, now | difference |
|---|---|---|---|---|
| Download | 6698, 6886 | -2 % (-21 to 13) | 8138, 9675 | 2 % (-14 to 60) |
| Upload | 10628, 10698 | 3 % (-11 to 23) | 16610, 17167 | 1 % (-15 to 17) |
| 500 UDP trips | 1615, 1806 | 3 % (-17 to 29) | 2073, 2563 | 10 % (-35 to 57) |

So by this clock no difference shows on either machine: the rounds differ among themselves by more. TCG spends much of its time outside the guest's instructions, which is why the table before this one is the one that tells the stack's own cost.

## What it costs an idle machine

QEMU x86-64 on LEG9 (TCG), one virtio card with its address, a minute without traffic, the switches of every CPU a second:

| Build | 4 CPUs | 1 CPU |
|---|---|---|
| Before | 672, 653 | 565, 571 |
| This change | 653, 652 | 566 |

So the held calls add nothing to an idle machine. They do not make it quieter either: the look every 10 ms stays (plan, 7).

## Open

- **The A733's radio passed over visits** in RI11 and RI13: up to 1028 in a minute, each such minute with one call that the radio's service did not answer in time. The radio's driver waited inside a call for the chip's buffers; it no longer does (205-DRV-0195). With pings alone none was passed over since, in RI14's hour, RI15 and RI16. Under `netbench` the stack still reaches its limit for that card, 2000 ms in 5 s: a frame costs it 1.3 to 2.4 ms in calls to `wlan`. That is 205-NET-0149.
- **An upload on one CPU** (above): 19 % slower, its cause not looked into further than the wakes.

## Related

[205-DRV-0192](https://github.com/NikolayUvarov/gcu_undocumented_func/tree/claude/205-DRV-0192-the-a733s-radio-by-its-interrupt) (the radio's interrupt); 550-NET-0147 (the lost DISCOVER, found in the same runs); [205-NET-0120](../issues-done/205-NET-0120-a733-loaded-latency-and-netbench-accounting.done) (the wired card under load).
