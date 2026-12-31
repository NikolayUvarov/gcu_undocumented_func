# 550-DRV-0029 — `bcm_wifi` receives OFDM from weak access points, and tells the station so

**Type:** driver · **Owner:** `DRV` · **Priority:** P1 · **Status:** in progress (2026-12-31: 802.11g the default; a weaker access point is left) · **Blocked by:** — · **Main task:** [550](550-network-on-real-hardware.md), through [550-DRV-0006](550-DRV-0006-broadcom-wifi.md) · **Constitution:** MC-6.1, MC-12.1, MC-12.3

## Problem

On the MacBook Pro, `bcm_wifi` receives CCK (802.11b) frames well. OFDM frames (802.11g) come through only from strong senders: access points at −43 dBm answered our 6 Mbit/s probe requests, but their OFDM acknowledgements were not received ([550-DRV-0028](../issues-done/550-DRV-0028-bcm4331-transmit-power.done), runs of 2026-10-14).

Two things follow:
- **The radio says 2.4 GHz without OFDM.** `bcm_wifi` reports `bands` = 1, so the station `wlan` keeps to 802.11b rates. With `idl/wlanhw.wit` 1.1, `BAND_2GHZ_OFDM` (4) in `info.bands` tells it otherwise.
- **The test asked for blocks the network.** With `data/wifitest.txt`, `bcm_wifi` serves the station only after its whole test, so the station and the stack wait for it (requests-NET.md, "The stack waits for the station…").

## Findings so far

The 550-DRV-0028 runs, 2026-10-14:
- **Stage 3 matches b43.** It matches b43's HT-PHY init register for register, and every table value for value. b43's HT path itself sets no AGC and runs no receive calibration.
- **Not the cause:** which core transmits, CDD, how the gain is split between the radio and the baseband, and PHY table 2's gains.
- **The cause is core 2.** With core 2's analog front end switched off, access points at −43 and −44 dBm acknowledged every 6 Mbit/s request, nearly at the first try. Switching off core 0 or core 1 did not help.
- **Core 1 receives about 30 dB weaker than cores 0 and 2.**
- **Core 2's front end is now off by default** in the radio, on `claude/ASR-DRV` and `fast-test` until its gate.

## Plan

1. **Confirm on the MacBook Pro:** OFDM at 6, 12, 24 and 54 Mbit/s with core 2 off, against every network heard. This is the run on `fast-test` 5b0eb1e or later.
2. **Report OFDM to the station:** set `BAND_2GHZ_OFDM` in `info.bands` once `idl/wlanhw.wit` 1.1 is on `main`, and serve 1.1.
3. **Look for why core 2 spoils OFDM,** and whether a receive calibration or its gain setting lets it take part again. Also look at core 1's weak signal.
4. **Serve the station while the test runs, or answer it at once,** so the test no longer holds up the network.

## Acceptance criteria

- [ ] **OFDM from weak senders.** On the MacBook Pro, OFDM acknowledgements and frames from access points at −45 dBm or weaker are received in most tries, at 6 to 54 Mbit/s. (2026-12-30: every rate and length, but from an access point heard at −35 dBm.)
- [x] **802.11g for the station.** `bcm_wifi` reports `BAND_2GHZ_OFDM`, and `wlan` joins a WPA2 network as an 802.11g station. (The MacBook Pro, 2026-12-30.)

Evidence for this machine only (MC-12.1).

## Progress

- **2026-10-14: plan item 4, the station answered during the test** (`bcm_wifi/src/serve.rs`, on `claude/ASR-DRV` and `fast-test` until its gate). With `data/wifitest.txt` and a station to serve, `bcm_wifi` answers the station's requests while the test's stages run:
  - `info` is answered as it is (the SPROM's MAC address, 2.4 GHz, channels 1–13, no channel set);
  - `set-channel`, `set-filter` and `send` answer `busy`;
  - `receive` answers `empty`, and `wait` answers none.

  So `wlan` starts and keeps its loop, and `netstack` no longer waits for the test's end. After the test the radio is served as before.
- **2026-10-14, the eighth run, `fast-test` f1f30f6 (plan item 1): OFDM is received with core 2 off.** Directed requests, acknowledged of 3, with core 2's front end off:

  | Network (channel, signal) | 1M | 6M | 12M | 24M | 54M | 6M, core 0 alone | 6M, all cores on |
  |---|---|---|---|---|---|---|---|
  | `Tenda_E25140` (3, −38) | 3 | 3 | 3 | 3 | 3 | 3 | 1 |
  | `David_2.4G` (1, −43) | 3 | 3 | 3 | 3 | 0 | 3 | 1 |
  | `un2` (1, −44) | 3 | 3 | 2 | 3 | 3 | 3 | 0 |
  | a network at 4A:5D:F8:22:99:39 (6, −44) | 3 | 3 | 3 | 3 | 2 | 3 | 0 |
  | `Xiaomi_7C34` (6, −45) | 3 | 2 | 3 | 3 | 2 | 2 | 0 |
  | `TP-LINK_POCKET` (6, −38) | 0 | 0 | 0 | 0 | 0 | 0 | 0 |

  - **Every OFDM acknowledgement counted reached the host as a good OFDM frame**, at about −40 to −49 dBm on core 0 and 30 dB less on core 1.
  - **Core 0 alone does as well as cores 0 and 1.**
  - **With every core on, OFDM fails again.**
  - **`TP-LINK_POCKET` answers nothing on channel 6,** as in every run there.
- **Plan item 2 waits for `idl/wlanhw.wit` 1.1 on `main`** (`BAND_2GHZ_OFDM` is in `libmind/src/network.rs` on `fast-test` only). The criterion's first half is met at −45 dBm in most tries, up to 24 Mbit/s and mostly at 54.
- **The same boot: `wlan` got the radio's `info` 2 s after it started** (`[WLAN] RADIO B8:F6:B1:1B:0F:07, 13 CHANNELS, 2.4 GHZ 802.11B`), during the test, and `bcm_wifi` served it after the test. No scan was asked of the station afterwards: no program holds its configuration client yet (the tools track's part, `SLOT_WIFI`).
- **2026-10-14: plan item 2, `bands` = 5** (`BAND_2GHZ | BAND_2GHZ_OFDM`, `idl/wlanhw.wit` 1.1's bit 2, whose wire is 1.0's), in both `info` answers. The answer during the test counts too, because `wlan` asks once, when it starts. This answers the network track's request, now taken from `requests-DRV.md`. Since `main` 3be9671 brought 1.1, it is written with `mind::network`'s constants.

- **2026-10-21: CoolNet2's OFDM is not received at all,** with core 2's front end off ([550-DRV-0036](../issues-done/550-DRV-0036-the-radios-traffic-in-the-log.done)).
  - Over seven periods of 10 s on channel 8, the radio received 210 to 428 good CCK frames each period, no good OFDM frame, and 2 to 8 OFDM frames with a bad PLCP header.
  - This network's signal was not measured in that run.
  - Until OFDM comes through, the station is offered 802.11b only ([550-DRV-0037](../issues-done/550-DRV-0037-802-11b-until-ofdm-is-received.done)). So this task's criterion "802.11g for the station" is met only with `data/wifi-ofdm.txt`.

- **2026-10-21: what the next run with `data/wifi-ofdm.txt` will tell.** Two things differ from the runs of 2026-10-14, where OFDM came through:
  - **the channel:** CoolNet2 is on channel 8, and those runs probed networks on channels 1, 3 and 6 only. Channel 8's values in the radio's and the PHY's tables follow the same steps as the channels around it, so a slip in one entry is not likely, though not ruled out;
  - **the frames:** those runs counted acknowledgements, 14 bytes; the access point's data to the station is longer. A receiver that keeps the start of a frame and loses its later symbols decodes the one and not the other.

  Until now a frame with a bad FCS never reached `bcm_wifi` outside the test, so "no good OFDM" could not be told apart from "no OFDM heard". Now, with `data/wifi-ofdm.txt` (`bcm_wifi/src/serve.rs` `ofdm_lines`, `radio.rs` `Counts`):
  - frames with a bad FCS or PLCP are kept and counted, not queued for the station;
  - every period that logs traffic adds two lines: OFDM frames good and with a bad FCS by rate (6 to 54 Mbit/s) and by length (up to 64 bytes, 65 to 256, longer), and the mean power by core of each, with how many were clipped;
  - **`cores-off=<0 to 7>` in the file** switches off the front ends of the cores in that mask (core 0 is bit 0) in place of core 2's alone: `cores-off=6` leaves core 0 alone, `cores-off=0` every core on. The boot logs the cores it switched off.

  What each outcome would mean:
  - **long frames with a bad FCS, short ones good:** the frame's start is received and its later symbols are not. Next: the receive gain held through a frame, IQ balance, frequency tracking;
  - **almost nothing at OFDM, good or bad, at a power that should be received:** the receiver does not detect OFDM on channel 8. Next: `--wifitest`'s probes there, and channel 8's tables against b43's source;
  - **good frames with another core set:** the cores, as on 2026-10-14.

- **2026-10-21, the first run with the counts heard nothing** (`fast-test` 5a28fe6, `data/wifi-ofdm.txt`, developer mode):
  - with frames with a bad FCS and a bad PLCP header kept, the station's scans heard no access point at all ("SCANNED, 0 ACCESS POINTS"), on the boot and twice more over the link;
  - `bcm_wifi` did not fault. Nothing was sent, so no traffic line showed what came in;
  - the boot before, the same radio in 802.11b without the kept frames had heard 15 access points.

  **What follows.** A frame whose PLCP header failed is mostly noise the receiver took for a frame's start. Kept, such frames seem to crowd out the rest; the cause is not measured.
  - **Now `bcm_wifi` keeps only frames with a bad FCS,** whose header held.
  - **A frame with a bad FCS weaker than -75 dBm on every core** is counted apart, as noise, not by rate.
  - **If no good frame comes for 5 s** while they are kept, it stops keeping them and says so, so the station keeps its network.
  - **In this test the receiving side is logged every 10 s,** sent or not.

- **2026-10-21, the counts on the MacBook Pro: long OFDM frames never come through** (`fast-test` a96b1f0, `data/wifi-ofdm.txt`, core 2 off, CoolNet2 on channel 8 at -45 dBm; nine periods of 10 s, 40 pings of the gateway among them):

  | OFDM frames by MPDU length | Good | Bad FCS | Good share |
  |---|---|---|---|
  | up to 64 bytes | 5409 | 1491 | 78 % |
  | 65 to 256 bytes | 61 | 161 | 27 % |
  | more than 256 bytes | 2 | 152 | 1 % |

  - **By rate:** 24 Mbit/s 4427 good of 4445; 54 Mbit/s 114 of 142; 6 Mbit/s 895 of 2576; 48 Mbit/s 8 of 44.
  - **The power does not explain it.** The mean power by core was -41/-71/-115 dBm for good frames, -43/-72/-115 for bad ones. No frame with a bad FCS was weaker than -75 dBm on every core.
  - **The clipped flag** was set on every OFDM frame, good or bad. What that bit means on this PHY is not checked.
  - **The station all the same:** it joined as 802.11g, DHCP 0.3 s after the join, and the gateway answered 39 of 40 pings.
    - The replies are short frames: 38 of 51 frames of 65 to 256 bytes were good in that period.
    - Our own frames went up to 54 Mbit/s, 40 of 41 acknowledged.
  - **No starvation:** with only bad-FCS frames kept, the 5 s guard never fired. The station's scan heard 12 access points, CoolNet2 among them.
  - **Unlike the run of the morning** (550-DRV-0036, without kept frames), good OFDM frames come in by the hundred. Why is not known: the kept frames, or something since.

  **What it points to.** A frame's start is received well and its later symbols are not, at the same power. So the next things to look at are those that act along a frame:
  - the phase and frequency tracking on the pilots;
  - the sampling clock;
  - the receive gain changing within a frame.

  A count by duration in symbols rather than bytes would tell time from length. The 6 Mbit/s frames may be partly HT frames from other networks whose HT part was not decoded.

- **2026-12-30, OFDM received at every rate and length, and 802.11g the default** (the MacBook Pro, release 202612130732, commit e1dca78729d1; `bcm_wifi` of that tree with 802.11g offered and the frames to this station counted apart, put in with `replace` over the cable; the access point on channel 8):

  | Cores on | The external LNA | Frames to this station of more than 800 bytes, good / bad FCS | At 54 Mbit/s |
  |---|---|---|---|
  | all three, 6 runs | held off (550-DRV-0039) | 4,554 / 159 (97%) | 1,702 / 84 (95%) |
  | 0 and 1, 2 runs | held off | 2,378 / 73 (97%) | 622 / 42 (94%) |
  | 0 alone, 3 runs | held off | 3,589 / 150 (96%) | 821 / 77 (91%) |
  | all three, 1 run | under the PHY's control, on | 324 / 0 | 74 / 0 |
  | 0 and 1, 1 run | under the PHY's control, on | 271 / 3 | 15 / 1 |

  - **Each run:** 300 or 1,000 pings of 1,400 bytes, one after another. All but a few in a thousand were answered; one data frame of about 11,000 sent was lost.
  - **802.11g against 802.11b,** three rounds in turn, five downloads of 2 MB each: with 802.11g 15 of 15 ended within `fetch`'s 10 s, at 336 KiB/s in the median (218 to 903); with the release's 802.11b 10 of 15, at 209 KiB/s (193 to 272).
  - **What it does not explain: why October's runs failed.** Neither core 2 nor the LNA is the cause by itself, since with both on OFDM came through now. The receive side of the driver has no other change since. [hwdocs/bcm4331.md](../hwdocs/bcm4331.md) has what is known and a guess to test: the noise of the SuperSpeed dock the machine ran from then.
  - **What changed in the driver** (this branch):
    - 802.11g is offered always;
    - every core's front end stays on, as the PHY's set-up leaves it: core 2's off did no better, and the front end that hears best can differ with the sender;
    - `data/wifi-ofdm.txt` only counts what is received now, and `cores-off=` in it still switches cores off for a test.

- **2026-12-30, 21:38 UTC, a release with 802.11g as the default** (a bench release of `main` with this branch, slot B of the MacBook Pro): after the restart the station joined its WPA2 network by itself as 802.11G, at 24 Mbit/s for a start.
  - 300 pings of 1,400 bytes, twice: none lost, 10.7 and 12.0 ms in the mean.
  - Ten downloads of 2 MB in two sets of five: all ended, at 238 to 901 KiB/s, 436 in the median.
  - The Effector server's agent on the machine came back and stayed online over this link.

## Related

[550-DRV-0028](../issues-done/550-DRV-0028-bcm4331-transmit-power.done), [550-DRV-0027](../issues-done/550-DRV-0027-bcm4331-frame-service.done), requests-NET.md (the station's rates; the stack's wait), `bcm_wifi/`.
