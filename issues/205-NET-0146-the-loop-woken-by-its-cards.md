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
5. **A busy `netstack` keeps the thread.** While its clients ask without a pause, the loop reads its cards at each request, and a wake only costs. So a wake that comes within a millisecond of the loop's last turn, after two or more requests since the wake before it, is not answered yet. The loop then waits a millisecond at most for its next request. The first such wait in which none comes ends it, and the thread is let go. `wlan` does not do so: it has nothing to gain from it that was measured (RI12 had it: the quickest answers were the same as without, and the mean, 7.8 to 8.9 ms, is within what the air does).
6. **The drivers** count a ring that holds frames in `wait`, and answer it also for the frames a `kick` brought.
7. The look every 10 ms stays, for drivers whose `wait` does not answer. A longer look for the others is a task of its own.

## Acceptance criteria

- [x] Host tests: only a call with the loop's own badge is a wake; a service that may not badge its endpoint keeps to its period; a driver passed over is not asked for again; one out of use is not waited for; a failed `wait` keeps to the 10 ms; a busy loop keeps the thread until its clients stop (`tests/held_wait_host.rs`, 8 tests; `the_thread_at_the_radios_wait_is_told_once_what_the_asks_brought`; `netring_host`).
- [x] QEMU x86-64: `netbench` before and after on one machine, with 4 CPUs and with 1 (below).
- [ ] QEMU x86-64 and aarch64: the gate's groups "network, TLS and Effector" and the communication clients; `slowradio`.
- [ ] A driver stopped under a held `wait`, and the connection going on afterwards (`svckill`, 500-ASR-0020).
- [x] The A733 with this change, not its prototype (2026-12-31, RI8, RI10, RI11 and RI13): the table above. Lost: none of 35350 wired pings, 7 of 28700 at 5 GHz, one of 15100 at 2.4 GHz. RI13's image then ran an hour at 2.4 GHz (RI14): 3 of 261400 lost, no visit passed over.
- [x] What an idle machine spends, before and after (below).

## What it costs a busy loop

`netbench` asks without a pause, so a wake saves it nothing. Three builds side by side on LEG9 (TCG), each on CPUs of its own that it changed every round, three rounds; medians in ms for 8 MiB down, 8 MiB up and 500 UDP trips:

| Build | 4 CPUs: down, up, UDP | 1 CPU: down, up, UDP |
|---|---|---|
| Before (550-NET-0147's tree) | 7952, 12625, 1554 | 6080, 7965, 1310 |
| A wake answered at every read (the first form) | 9520, 12418, 1928 | 9439, 8480, 1327 |
| This change | 6920, 11992, 1644 | 4866, 8857, 1320 |

The first form made a download 55 % slower on one CPU. That is why a busy loop keeps the thread. With it a download is 13 to 20 % quicker than before. An upload is 11 % slower on one CPU and 5 % quicker on four. Runs of one build differ by a third, so the small differences say little.

## What it costs an idle machine

QEMU x86-64 on LEG9 (TCG), one virtio card with its address, a minute without traffic, the switches of every CPU a second:

| Build | 4 CPUs | 1 CPU |
|---|---|---|
| Before | 672, 653 | 565, 571 |
| This change | 653, 652 | 566 |

So the held calls add nothing to an idle machine. They do not make it quieter either: the look every 10 ms stays (plan, 7).

## Open

The A733's radio passed over visits in two runs of four: 649 in a minute of RI11, 1028 and 498 in two minutes of RI13. Each first of these minutes had one call the radio's service did not answer in time. The radio's driver waits up to a second for the chip's buffers inside a call, which is DRV's to look into.

## Related

[205-DRV-0192](https://github.com/NikolayUvarov/gcu_undocumented_func/tree/claude/205-DRV-0192-the-a733s-radio-by-its-interrupt) (the radio's interrupt); 550-NET-0147 (the lost DISCOVER, found in the same runs); [205-NET-0120](../issues-done/205-NET-0120-a733-loaded-latency-and-netbench-accounting.done) (the wired card under load).
