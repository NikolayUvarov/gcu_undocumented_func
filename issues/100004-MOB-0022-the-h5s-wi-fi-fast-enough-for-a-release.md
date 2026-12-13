# 100004-MOB-0022 — The H5's Wi-Fi fast enough for a release through Effector

**Type:** driver (`bcm_fmac`'s data path) · **Owner:** `MOB` · **Priority:** P1 · **Status:** in progress (2026-12-11: throughput fix in `main` since e7632f474; bounded pump/meter since 3a466f51c; weak-link ring and long-load validation remain) · **Blocked by:** weak-link ring correction and coordinated NET interface landing; NET has answered the draft · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md) · **Roadmap:** track H · **Constitution:** MC-2.3, MC-11.5, MC-12.1, MC-12.2, MC-12.3

## Status reconciliation — 2026-12-11

The glomming/call-overhead changes landed in `e7632f474` on 2026-12-03;
the bounded pump and interval meter in `3a466f51c` on 2026-12-09.
NET answered the ring proposal on December 3: the shape is accepted,
conditional on fixing weak-link behavior, source checks and bounded
attach failure. The interface/radio pair must then land together.
The `c76bde026` ring draft is not in main. NET-0109's no-ring queue fix
is in main (`a1046e5df`), but its H5 loaded rerun remains distinct.
The successful updates below do not close sustained-loss/weak-link criteria.

Checked against main `3621ddd96` and the landing records. Dated progress
below describes its original configuration; see the [status audit](../issues-audit/2026-12-11-board-task-status-audit.md).

## Problem

The Orange Pi Zero Plus2 (H5) joined the maintainer's network over its AP6212 on 2026-12-03 (100004-MOB-0015) and its
Effector agent `mind_c6011736a9a6e7b3` came online. A release through Effector then failed: release 202612030802
(31 024 075 bytes) by `update_agent` ended `upload` after 540 s, with 13 858 KiB received at 16 KiB/s
(`[NETSTACK] TCP SOCKET 1 CLOSED: 13858 KIB IN 842577 MS, 16 KIB/S`). Every minute `netstack` said
`CARD 2 IN THE LAST MINUTE: ~900 FRAMES TAKEN, … ~800 VISITS PASSED OVER AS ITS 2000 MS OF DRIVER TIME IN 5 S WERE SPENT`,
and its first `attach` was refused: `CARD 2: FRAME RING REFUSED (Invalid): A CALL A FRAME`.

An SDIO card at mmc1's 50 MHz module clock (12.5 MHz card clock, four lines) moves megabytes a second; the target is a
31 MB release in a few minutes, so the board updates without the cable.

## Plan

1. Measure on the board where the time goes per frame: the chip's polls and transfers, the calls, the queues.
2. Fix what is `bcm_fmac`'s; serve the network stack's frame ring (net.wit 1.2) where the interfaces allow it.
3. Ask `NET`, `KRN` and `EFF` for what is theirs.
4. Show a release through Effector confirmed by `init`.

## Acceptance criteria

- [x] The causes measured on the board, with the log lines (below).
- [x] `bcm_fmac`'s part made and host-tested; what is not `bcm_fmac`'s asked of its track (NET, KRN, EFF, below).
- [x] Throughput before and after, measured on the board (below).
- [x] A release through Effector confirmed by `init` on the H5 (202612031120, below).
- [x] NET's answer on the frame-ring draft: shape accepted with explicit conditions on 2026-12-03.
- [ ] The coordinated frame-ring implementation and evidence that it is as good as calls on a weak link.

## Progress, 2026-12-07

Release 202612071704 (541283cda: main 1ce4c4de3 with DRV-0125/0124) confirmed in slot A over Wi-Fi, B retained. Four 1 MiB deliveries completed at **91.5, 112.4, 115.0 and 109.6 KiB/s**, each SHA-256 matched. Idle gateway ping: **30/30**, mean 25.963 ms; five pings during a confirmed active delivery: **5/5**, mean 60.647 ms, maximum 146.045 ms. The latter is a small sample, not evidence of long-term stability.

[Timings and reproducible diagnostic source](../docs/boards/2026-12-07-h5-timings.md) record full `kbench` results, five exact 1000-alive rounds, one-page map/free timing and radio counters. The one-page measurements exclude IPC and do not establish the entire driver call's cost. Exact empty-without-map counts and ten-second busy-turn measurements still need instrumentation. The ring draft was not installed in this run; weak-signal loss remains open. NET's answer agrees to the 1.1 shape and assigns the interface/station implementation to NET once MOB's weak-link fix is shown.

### Later on 2026-12-07: long transfers fail on the no-ring path

Three attempts to deliver the 33011896-byte diagnostic release 202612071900 ended `upload` without activating a new slot: operations `20261207190243.654154684_005828`, `20261207190432.358672174_005829` and `20261207191437.964244706_005831`. The active software remained release 202612071704. The third attempt followed rejoin and a verified shell foreground; the first console shortcut had left wm focused, so the second attempt is not a console-versus-wm comparison.

The serial log records `/api/commands/file BODY: Transport`, multi-second TCP stalls, then Wi-Fi deauthentication (reason 4), automatic rejoin and DHCP recovery. The second connection closed after 5460 KiB in 185437 ms (29 KiB/s); that is a socket total, not the verified archive offset. Nearby firmware counters show no receive drops or sequence gaps. Effector intentionally exited after 300 s without a server answer, was restarted by init, recovered the failed command and eventually acknowledged it. This is not a crash or a board reboot. A later signal sample was -62 dBm; gateway ping returned 5/5, minimum/mean/maximum 18.408/287.029/800.880 ms.

The root cause of the radio-path stalls is not isolated. The prior short successful runs do not establish long-transfer stability. The existing EFF request to resume a partial download was supplemented on main (`fb7e915e3`) and EFF/NET notified on `internal-dev-messages`; a fourth identical download was not attempted. [Detailed observations](../docs/boards/2026-12-07-h5-timings.md#later-long-transfer-failures).

## Progress, 2026-12-08

[EFF-0037](../issues-done/801-EFF-0037-resume-incoming-downloads.done) resumed the actual 33,029,568-byte signed update after `Http(Closed)` at acknowledged offset 19,595,264. The whole digest matched, and combined source `51ea90c03` reached confirmed slot B as release 202612080419. The download took about 301 s including recovery. This satisfies a practical interrupted-update case, not link stability: during that download on the previous no-ring/display build, gateway ping lost 8 of 20 requests (mean of replies 295.608 ms, maximum 835.905 ms).

The new release includes the 32-attempt TX pump bound and minute backpressure counters. Its current station path still refuses frame-ring attachment and uses calls; the bound is not credited as a fix for that path's stalls. Idle observations on the new build show no queue pauses, missing credit, flow refusals or poll errors; their bounded minute maxima now reset. Loaded counters now show 668/892 RX queue pauses without BCM drop/gap/credit/flow/error, alongside 1212/1887 netstack budget skips and a 7.778 s TCP receive pause. Two separate loaded ping windows received 40/40, with 88.832/142.267 ms means. A station-queue overflow path is identified in WLAN source; actual station drops on this run remain unmeasured. NET owns that correction; its request keeps event/control progress and card fairness explicit. The subsequent EFF-0038 release 202612080506 confirmed in slot A, with B 202612080419 retained. A 33 MB and an 8 MiB ordinary `deliver_file` were refused `bounds` before transfer by the owner's policy; the following idle ping sample is explicitly excluded from loaded measurements. The policy was not raised for a diagnostic.

## Measured on the board (2026-12-03)

The Orange Pi Zero Plus2 on the bench release `claude/MOB-h5-bench-wifi` 23bad0fed (slot B, `main` 9324d1878 with
100004-MOB-0015, NET-0103's `wlan` side, KRN-0318), joined to CoolNet2 on channel 8 (RSSI -59 to -66 dBm). Builds of
`bcm_fmac` were replaced over the link (until the next boot) with the minute's line every 10 s. Throughput is a random
file by Effector's `deliver_file` into `data/inbox/`, timed from the operation's start to its end
(`~/.local/share/mind-bench/mob22/deliver-time.sh`).

**Before** (23bad0fed's `bcm_fmac`): 512 KiB in 24.3 s, 1 MiB in 44 to 52 s: **19 to 23 KiB/s**. The gateway's ping
10 to 57 ms idle, 13 to 608 ms (mean 77) during a download; hesere.uz's 69 to 184 ms.

**Where the time goes** (`bcm_fmac`'s lines during a download, 10 s each):
```
DATA PATH, LAST 10 S: 7871 CALLS (MOST 1406 US): RECEIVE 4854 AT 182 US, SEND 86 AT 124 US, EVENT 2931 AT 249 US, WAIT 0 AT 0 US, OTHER 0; 981 IDLE WAITS
THE CHIP, LAST 10 S: 8852 POLLS AT 20 US (MOST 1721 US), STATUS READ 13 US (MOST 363 US); 162 FRAMES READ AT 257 US (MOST 794 US), 127 READS FOUND NONE
FRAMES, LAST 10 S: 140 RECEIVED, 0 DROPPED AS THE QUEUE WAS FULL (MOST 3 HELD), 86 SENT AT 29 US (MOST 270 US), 0 SENDS ANSWERED BUSY
```
- **Not the SDIO side:** a frame of up to 1.5 KB is read in about 250 us, the chip's status in 13 us, a frame sent in
  30 to 90 us; nothing was dropped and the queue never held more than 3. The chip's power save (WLC_GET_PM) is 0, off.
- **The calls:** `wlan` called `bcm_fmac` 5500 to 8300 times in 10 s for 50 to 230 frames: after each request it serves
  and at each tick its `pump_full` asks `event` and `receive` until either is empty. Each call took about 200 us in
  `bcm_fmac`. Timed in parts: the loop's poll of the chip 19 us; **from the received call to the decoded one 98 to 106 us**,
  which for these buffer calls is mapping the client's page (`wire::take_buffer`); the reply with the mapping's end
  72 to 97 us. A clock read costs 0.6 us, `process::alive` 2 us.
- **The stack:** `netstack` polls card 2 at each turn of its loop, and each poll is at least one buffer call to `wlan`,
  which then pumps `bcm_fmac` before it takes the next call: card 2 spent its 2000 ms of driver time in 5 s and was
  passed over about 800 times a minute. Once spent, a card waits for a bucket of 500 ms to age out, which fits the
  ping's spikes of 190 to 770 ms (a guess: `netstack`'s own time was not traced).

**`bcm_fmac` alone** (e9e7205b9, an empty `event` or `receive` answered unmapped): those calls took 62 to 104 us, card 2
was passed over 135 times a minute, but the download stayed at **26 to 30 KiB/s** (1 MiB in 34 to 39 s) and the ping
still had spikes (191 and 770 ms among 30).

**The frame ring** (MOB's draft for NET, below; the bench release 202612030907 of `claude/MOB-h5-bench-wifi-3` ea41e8adc
over the cable, confirmed in slot A at 10:09 UTC):
```
7.520 bcm_fmac: [BCM_FMAC] FRAME RING ATTACHED (PASSED ON BY PID 24): 32 SLOTS EACH WAY; FRAMES NO LONGER A CALL EACH
7.530 netstack: [NETSTACK] CARD 2: FRAME RING ATTACHED
43.270 init: [INIT] TRIAL BOOT CONFIRMED: THE EFFECTOR SERVER ACCEPTED THE AGENT'S HEARTBEAT 36 S AFTER READY
```
`netstack` passed over card 2 no more, `wlan` called `bcm_fmac` about 100 times a second instead of 800, but 1 MiB still
took 35.7 s (29 KiB/s): the calls were not the limit either.

**The cause: frames lost in the chip's reading.** An experiment's line (SDPCM sequence gaps, the frames drained as too
long, the frame before each gap):
```
EXPERIMENT: GAPS 25 (LAST 193 TO 194 AFTER A FRAME OF 3104), BAD 0 (…), DROPPED 72, META 1015 200000010001c200
EXPERIMENT: "bus:txglom" = 7
```
During a 1 MiB download 72 frames were drained and dropped as longer than the 2 KiB receive buffer, and 25 sequence
numbers were skipped, the last after a frame of 3104 bytes: the firmware glommed two frames into one superframe
(`bus:txglom` 7, its default), which the reading took for one frame too long. About 7% of the TCP segments were lost
there, which holds a sender with a 130 ms round trip to about 25 KiB/s. With `bus:txglom` 0 (accepted, read back 0):
no gap, no drop.

| Build on the board (2026-12-03) | 1 MiB | 2 MiB | CoolNet2's RSSI |
|---|---|---|---|
| 23bad0fed's `bcm_fmac` (before) | 39 to 51 s, 20 to 26 KiB/s | — | -59 to -64 dBm |
| empty calls unmapped (e9e7205b9) | 34 to 39 s, 26 to 30 KiB/s | — | -64 dBm |
| the ring, glomming on | 35.7 s, 29 KiB/s | — | -63 dBm |
| glomming off, calls a frame (b8561c294's) | 12.1 s, 85 KiB/s | 18.4 s, 112 KiB/s | -59 to -66 dBm |
| glomming off and the ring | 7.0 to 10.5 s, 98 to 147 KiB/s | 11.8 s, 173 KiB/s | -59 to -66 dBm |
| the Zero 3 over its Ethernet, for comparison | 4.6 s, 222 KiB/s | — | — |

Later the AP's signal fell to -68 to -71 dBm (the scans of 11:00 to 11:16 UTC; the flood ping of 200 full frames lost
7%, mean 116 ms, where it had lost none at 21 ms). There, glomming off with calls a frame gave 1 MiB in 15.5 to 19.6 s
(52 to 66 KiB/s), but with the ring three of five deliveries failed and the others took 69 s for 1 MiB and 125 s for
2 MiB, and `netstack` said
`CARD 2 IN THE LAST MINUTE: 576 FRAMES TAKEN, 83 REFUSED OR UNANSWERED`: the ring's transmit side was full, its frames
not taken in time. Why is not found yet (not traced): the ring stays a draft until it holds on a weak link too.

Experiments not kept: polling the chip without a break for 9 ms while frames flowed (one CPU's worth) doubled the ring's
throughput with glomming on (1 MiB in 17.6 s) but slowed it with glomming off; the chip's power save is off (WLC_GET_PM
0) as the firmware starts.

## The release through Effector (2026-12-03)

`claude/MOB-h5-bench-wifi-4` adbccde67 (bench -2's `main` 9324d1878 with MOB-0015, NET-0103's `wlan`, KRN-0318 and
DRV-0123/0124/0125, and this branch at b8561c294; no ring) as release 202612031120 (31 032 227 bytes) by
`board-release.sh` to `mind_c6011736a9a6e7b3`, the H5 then running slot A (bench -3) with an experiment's `bcm_fmac`
replaced over the link (glomming off, the ring refused, so frames a call each): `update_agent` from 11:21:34 to 11:34:19 UTC, `completed | updated 202612031120, slot B confirmed`:
```
0.090 init: [INIT] BUILD: BRANCH claude/MOB-h5-bench-wifi-4, COMMIT adbccde6750f
6.040 bcm_fmac: [BCM_FMAC] THE FIRMWARE'S GLOMMING TO THE HOST OFF ("bus:txglom" 0): READ BACK 0; A SUPERFRAME WOULD BE DROPPED AS TOO LONG
142.450 init: [INIT] TRIAL BOOT CONFIRMED: THE EFFECTOR SERVER ACCEPTED THE AGENT'S HEARTBEAT 135 S AFTER READY
143.420 updater: [UPDATER] SLOT B CONFIRMED ON THE DISK: INIT CONFIRMED THE TRIAL BOOT
```
The 12 min 45 s are the download, the staging, the restart and the trial; the download itself ended within the
server's 540 s (the log of that boot went with its restart). The AP's signal was -72 dBm at the trial's scan; its join
took two tries and DHCP a minute, hence the 135 s. On this release 1 MiB came in 25.1 s (42 KiB/s) at that signal.

## Made

On `claude/100004-MOB-0022-bcm-fmac-throughput` (from `claude/100004-MOB-0015-h5-wifi-wlanfm` 94e9c825a), each host-tested
against the model (`tests/bcm_fmac_host.rs`):
- **520c20a11:** the data path's lines once a minute (`DATA PATH`, `THE CHIP`, `FRAMES`: the calls by kind and their
  time, the chip's polls, status reads, frames read and sent with their time and the most one took); a poll leaves the
  frames past its queue of 8 in the chip instead of dropping them; `Radio::pump` and `serve_ring`, the radio's side of
  a frame ring (net.wit 1.2's layout), not served by `main.rs` until `wlanfm.wit` can pass a ring on.
- **e9e7205b9:** an empty `event` or `receive` answered from the request's words, before the client's buffer is mapped
  (calls 6 and 8, checked against the .wit by a test).
- **9b2cd3df7:** the test of a held frame dropped with its ring checks the frames sent after it.
- **b8561c294:** the firmware's glomming to the host off at the radio's start (`bus:txglom` 0, read back and said); the
  `FRAMES` line says the sequence gaps and the frames dropped as too long.

**MOB's draft for NET, not for landing** (`claude/100004-MOB-0022-wlanfm-ring`): `wlanfm.wit` 1.1 with `attach` and
`kick` (8b8afdd48), `wlan` passing the stack's ring and kicks on to a FullMAC radio (04639e8e0, bench only), and
`bcm_fmac` serving the ring it is passed (3f04fe24d, with b8561c294 merged in c76bde026). NET's to take, change or
refuse; it is MOB's to fix before that the ring's weakness on a weak link (above).

## Tested

- `tests/bcm_fmac_host.rs`: 65 tests (7 new); undoing each piece of the new code in turn (17 pieces) fails a test.
- LEG9's WSL2, `scripts/ci_local.sh` on this branch: at e9e7205b9 `build (x86)` (381 s) and `host tests` (1584 s); at
  9b2cd3df7 `build (aarch64)` (314 s), `aarch64: network, TLS and Effector` (1727 s) and `aarch64: the board from a
  device tree, under U-Boot` (118 s); at b8561c294 `build (x86)` and `host tests` (1286 s) again; all passed. QEMU has no
  FullMAC radio: none of this runs there. b8561c294 was built for aarch64 in the bench released above.
- The draft branch: `tests/bcm_fmac_host.rs`, `tests/wlan_fullmac_host.rs` (13) and `tests/idl_fuzz_host.rs` with
  `wlanfm` 1.1 passed; its bench built for aarch64.

## Asked of other tracks (internal-dev-messages, 2026-12-03)

- **NET** (`NET/2026-12-03T1137Z-MOB-…`): the cause was `bcm_fmac`'s; whether NET wants the frame ring for a FullMAC
  station as drafted (`wlanfm.wit` 1.1), another way, or not; `pump_full`'s calls after every request.
- **KRN** (`KRN/2026-12-03T1138Z-MOB-…`): a one-page MEM_MAP and its FREE cost about 100 and 70 us on the H5, so every
  IDL buffer call costs its server about 170 us; the aarch64 tick of 10 ms noted.
- **EFF** (`EFF/2026-12-03T1139Z-MOB-…`): the failed release's body was ended by the far end 539.9 s after it began; no
  heartbeat while a download runs; a failed download named `upload`.

## Not done, not shown

- The ring's weakness on a weak link (the transmit side full) is not traced; the ring is not in the release.
- The SDIO card interrupt (polled now, at the 10 ms tick at worst): an experiment that polled without a break doubled
  the ring's throughput with glomming on, which says the polling's latency costs too.
- Glommed superframes are dropped, not split: with `bus:txglom` 0 none came; a firmware that refuses it is said in the log.
- Steady throughput past 2 MiB on a good signal, and anything on another board or AP (MC-12.1).

## December 8 continuation: bounded ring work and measurements

The long-transfer failures and later TCP stalls remain unresolved. A separate confirmed ring-library defect is
fixed: a concurrently refilled transmit ring could keep `Radio::pump` in its transmit loop indefinitely; each pass
now attempts at most 32 slots, including invalid or held frames, before receiving and returning. The board's current
per-frame path does not use that loop, so this is not claimed as the cause of its failures.

The chip log now resets its actual interval maxima (previously lifetime peaks were labelled `LAST ... S`) and reports
queue pauses, final credit/flow refusals, poll gaps/errors and the empty-unmapped reply counts once per minute.
The [source and measurement note](../docs/boards/2026-12-08-h5-network-diagnostics.md) distinguishes these observations
from loss, firmware delay and scheduler delay. Source `9be2a3c4b` built for aarch64 and x86_64, then was published in
`fast-test` `92e084856`. After publication, all 70 BCM cases (five new) and 20 SDIO cases passed on the own branch.
The same driver was then deployed in combined source `51ea90c03`, confirmed H5 release 202612080419. Its minute counters are running; a 1 MiB delivery completed with its original digest in 7.368 s. This does not close the long-load or weak-link criteria: the deployed station still uses calls, and the successful 33 MB interrupted update is evidence of EFF-0037 resumption, not a radio fix. The measurement note gives the exact configuration and the mixed ping interval.


### Board run on the H5, 2026-12-13 (MC-12.1)

On release **202612130843**, exact `main` 7ffb81e37, installed through Effector (operation `20261213084400.337561922_001223`, slot B confirmed 40 s after ready) on the maintainer's Orange Pi Zero Plus 2 H5 with its expansion board and its card (U-Boot 2026.10 of Oct 05 2026, TF-A BL31 v2.15.0, SDHC MID 0x28 OEM "BE", 30535 MiB), Wi-Fi CoolNet2 on channel 8; console FTDI on LEG9 COM16 at 115200; system log `log:boot0110.log` and the console's capture in the bench's archive (`logs-2026-12-13/h5/`) and the bench releases after it: three releases of 38.7 MB each downloaded over the AP6212's Wi-Fi and confirmed (08:44, 09:04 and 09:16 UTC, about four minutes each), with `wlan`'s minute lines at up to 8609 frames, **0 dropped**, the station's queue full at times (up to 2525 stops a minute, NET-0109) and drained. The weak-link frame ring is still not made; this is a strong link (channel 8, the access point in the same room).

## Related

[100004-MOB-0015](../issues-done/100004-MOB-0015-wi-fi-on-the-h5-the-ap6212-over-sdio.done) (`bcm_fmac`, `wlanfm.wit`),
[100004-NET-0103](../issues-done/100004-NET-0103-a-fullmac-radio-that-wlan-drives.done) (`wlan`'s FullMAC side),
[100004](100004-two-allwinner-boards-before-the-phone.md).
