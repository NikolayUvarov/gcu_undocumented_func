# 213-DRV-0133 — `rtw89_wifi`: a station that tunes elsewhere ends the data mode, so the Ryzen rejoins a network that came back on another channel

**Type:** driver (`rtw89_wifi`) · **Owner:** `DRV` · **Priority:** P1 · **Status:** in progress (2026-12-09: in `main` since round 201; shown on the Ryzen after `wifi leave`; left: the case of the title, an access point back on another channel) · **Blocked by:** the Ryzen back on MIND Core (it has run Linux since 2026-12-03), then an access point that comes back on another channel · **Main task:** [213](213-amd-ryzen-pc.md) · **Constitution:** MC-6.1, MC-6.4, MC-6.5, MC-12.1, MC-12.2

## Problem

The Ryzen, boot 142 of its bench build (`861a7cf73578`, slot B), 2026-12-02. At 15:11:57 UTC the maintainer's access point
restarted, and every Wi-Fi station at the site lost it. The DEXP and the MacBook joined CoolNet2 again within 40 s, both
**on 2.4 GHz channel 8** (`JOINING CoolNet2 ON CHANNEL 8`). The Ryzen had joined it on **5 GHz channel 40**
(`A0:36:BC:11:F8:8C`, `DATAPATH ADMITTED ON CHANNEL 40` at 10.006 s) and never joined again:

- 2493.217 s: `HOLE 1 ON 40: NO BEACON OF A0:36:BC:11:F8:8C FOR 1000 MS`; 2502.230 s: `[WLAN] Joining: LOST`.
- From 2506.148 s to 3290.299 s, 19 scans, each `[WLAN] AUTO-JOIN: NO REMEMBERED NETWORK HEARD`.
- Meanwhile `rtw89_wifi` logged `TRAFFIC ON 40` every minute and no `SCAN:` line: the radio never left channel 40.
- At the next boot (143, 18:03 UTC) the same scan heard no CoolNet2 access point on 5 GHz channels 36 to 64, and the
  station joined `A0:36:BC:11:F8:88` on channel 8.

**Why.** The data mode serves the one channel it admitted (`service.rs`). Its `set-channel` answered `invalid` for every
other channel, and `wlan` goes on with a scan whatever a tune answers (`apply`). So every scan after the loss listened
on channel 40 alone. The network had come back on another channel, so no scan could hear it. `hwdocs/rtl8852be-service.md`
named this limit: "a station that loses its network there cannot scan elsewhere until the driver restarts". Nothing
restarted it: the receive stayed busy with other networks' frames on channel 40, so `QUIET_MS`'s stall never came.

`wlan`'s policy is not the fault: a scan after the loss, every 10 s and then every minute, is what the DEXP and the
MacBook (`bcm_wifi`) rejoined with.

## Plan

- **`service.rs`:** in data mode, a `set-channel` to any other channel this radio tunes (`band::band`) ends the data
  mode. The station that asks it has left the admitted channel's network: a scan after a loss, `wifi leave` and a scan,
  or a join elsewhere. `dot11` scans only when it is not joined or joining.
  - **Agreed with NET on 2026-11-28** (`internal-dev-messages`: DRV's question in
    `NET/2026-11-28T0920Z-DRV-re-0097-…`, NET's answer in `DRV/2026-11-28T1108Z-NET-re-0097-0098-…`). `wlan` never tunes
    the radio away while it is joined and means to stay: no background scan, no roaming, a rejoin on the same channel.
    So a tune to another channel can itself mean "the station left", with no change to `wlanhw.wit`. NET will ask for a
    `leave` call in a wlanhw 2.1 before `wlan` gains roaming or a background scan. DRV named that task 213-DRV-0117
    then, but never opened it; this is it.
  - The tune is answered `no-device`, wlanhw's "the radio is not up".
  - The service logs `Event::Left` and stops as `Fatal::Left` (the admitted channel, the one asked, whether the firmware
    was still told of a link). The data mode shuts down as for any stop.
  - Channels it cannot tune stay `invalid`, and the admitted one is still taken without a change.
- **`main.rs`:** a stop that is a leave (`receive_service::Stop::left`) is no fault. When the device stopped cleanly, the
  driver exits whatever the debug switch `RESTART_AFTER_FAILURE` says, and `init` starts a fresh driver. The fresh one
  serves receive-only and tunes every channel. `wlan` sees the new instance (550-NET-0061: a call that found the driver
  ended, or a channel of 0) and starts its station anew, and its next scan hears the network wherever it came back.
- **Lines:** `[RTW89] THE STATION TUNES TO CHANNEL c, OFF ADMITTED CHANNEL a: NO-DEVICE, THE DATA MODE ENDS; A FRESH
  DRIVER LISTENS ON EVERY CHANNEL (213-DRV-0133)`, then
  `[RTW89] THE STATION LEFT CHANNEL a FOR c: EXITING, SO THAT INIT STARTS A FRESH DRIVER THAT LISTENS ON EVERY CHANNEL (213-DRV-0133)`.
- **Not taken:**
  - a retune inside the data mode, as Linux's channel context moves. The data session is built one-way from the startup
    session, its checks hold the admitted channel's RF registers, and its calibration is that channel's;
  - a return to the receive-only service in the same process, which the 2026-11-28 message proposed. It would rebuild
    the startup session and the DMA rings that `init` clears between two instances. The restart reuses the path a
    stalled receive takes (801-DRV-0071). Its cost is the restart budget (Limits), and the in-process return is the way
    to remove that cost later.

## Acceptance criteria

- [x] Host cases (`tests/rtw89_service_cases.rs`, `tests/rtw89_connection_cases.rs` in `rtw89_service_host.rs`):
  - the admitted channel is taken and channels the radio cannot tune are `invalid`;
  - each other channel ends the data mode as `no-device`, with its line, nothing sent;
  - a model of boot 142: the station joined, its network silent, the rejoin on the same channel, then the scan's first
    tune ends the data mode;
  - the same after `wifi leave`, with the link still told to the firmware;
  - the whole path from the receive-only start: scanned on every channel, admitted on 6, then the scan after the loss
    ends the data service, and `serve`'s stop says the station left 6 for 1.

  Against the old `set-channel` the four new cases fail.
- [x] The full host tests, the x86 build and the x86 QEMU group that starts `wlan` (over `wlansim`; `rtw89_wifi` has no
  device in QEMU), on LEG9, 2026-12-03:
  - all of `scripts/host_tests.sh` with OpenSSH's server exits 0, at 5bdbdaf24; `rtw89_service_host` has 374 passed and
    1 ignored, and again at e4cebdb4b;
  - `scripts/ci_local.sh` at e4cebdb4b: "build (x86)" PASS, "x86: network, TLS and Effector" PASS in 2218 s;
  - `rtw89_wifi` builds without warnings. It is x86 alone (`build_aarch64.sh`'s `X86_ONLY`), so no aarch64 group
    builds it.
- [x] On the Ryzen: with the station joined, a scan after `wifi leave` (in software, no router restart, no cable out)
  logs both lines, `init` restarts `rtw89_wifi` once, the fresh driver's scan hears every channel, and the station
  joins CoolNet2 again. This holds for that machine, that driver build and that access point (MC-12.1); see Progress.
- [ ] On the Ryzen, on a build from `main`: the access point lost and back on another channel than the one admitted, and
  the station joins it again by itself, with no command typed. Added on 2026-12-09: it is the case in the title, which
  the criterion above reaches only through `wifi leave`.

## Progress

**2026-12-02, 21:47-21:50 UTC, the Ryzen, boot 143 of the bench build `861a7cf73578` (slot B).**
`rtw89_wifi` was replaced over the cable until the next boot (`replace`, under the lease) with this branch's driver
(657626d5e) built with the bench's `phy/tssi.rs` (213-DRV-0129, path A's DAC gain table unread), so that it differed
from the running driver by this fix alone; SHA-256 `941658ef71b5204e…`. Ethernet (card 0) held the default route
throughout. The ring: `logs-2026-12-02/ryzen-drv0133-leave-ring.txt` and `ryzen-drv0133-back-ring.txt` in the bench folder.

- The replaced driver joined CoolNet2 (`A0:36:BC:11:F8:88`) on channel 8: `DATAPATH ADMITTED ON CHANNEL 8` at 13436.514.
- `wifi leave` at the console: 13492.318 `LEFT THE NETWORK`. Then `wifi scan`:
  - 13500.803 `THE STATION TUNES TO CHANNEL 1, OFF ADMITTED CHANNEL 8 (THE FIRMWARE STILL TOLD OF A LINK): NO-DEVICE, THE DATA MODE ENDS; …`;
  - the device's stop, power-off and quiesce all `Ok`; 13500.805 `THE STATION LEFT CHANNEL 8 FOR 1: EXITING, …`;
  - 13500.807 `[INIT] rtw89_wifi PID=49 EXITED`, `RESTARTED PID=52` (from the replaced image); 13501.257 `SERVING WLANHW`;
  - `wlan`: `THE RADIO RESTARTED (IT HAS NO CHANNEL SET, ASKED BEFORE A TUNE)`, and 1 ms later
    `(A CALL FOUND ITS DRIVER ENDED)`: its station was started anew twice for one restart;
  - the client's scan, scanned again by the new station: access points heard on 5 GHz channels 36, 40, 44, 48, 52 and
    60, `SCAN: 20 PASSIVE TUNES, THE LONGEST 4535 US; 28 FRAMES KEPT` at 13506.694.
- `wifi join CoolNet2` from that scan's list: 13539.748 `DATAPATH ADMITTED ON CHANNEL 8`, 13539.816 `Joined`, 13540.549
  `DHCP 192.168.2.169/24 … ON CARD 2`.
- The boot image's driver was put back (`back=true`, 13578.4). Its station rejoined by itself:
  `AUTO-JOIN CoolNet2: JOINED (TRY 3)` at 13615.356, DHCP as before. The cable's lease was released.

**Not shown:** the access point itself restarting on another channel. That needs the maintainer's router, and was not
asked for. The driver's path is the same, a scan's tune off the admitted channel, and the host model covers the loss
before it. Nor was this branch's own `tssi.rs` (main's) run on the Ryzen.

**Seen besides:** the scans after each driver start missed CoolNet2 on channel 8 now and then (`NO REMEMBERED NETWORK
HEARD` on try 1 after the replace, tries 1 and 2 after the put-back); try 2 and try 3 heard it. One possible cause, not
measured: on a channel where the station may send, it dwells `DWELL_ACTIVE_MS` (100 ms) for a probe's answer, but
the receive-only driver refuses the probe request, so the channel is listened to for less than one beacon interval
(102.4 ms) less the tune.

**2026-12-09: in `main` since round 201** (423725cb41be, 2026-12-03; the branch's commit 43fe07551), with the gate of that
round green.
- The driver run on the Ryzen above is `main`'s `rtw89_wifi` but for one comment line: the branch's 657626d5e with the
  bench's `phy/tssi.rs`, which is 213-DRV-0129's as landed in the same round. The branch then put that comment on one
  line (e4cebdb4b).
- **Left:** the access point itself back on another channel. No MIND build has run on the Ryzen since 2026-12-03 17:17
  UTC: it runs Linux for the maintainer's other project, and its MIND agent is offline. Once it runs `main` again, the
  next restart of the access point on another channel shows it, or the maintainer's router moved to another channel on
  purpose, if he wants that.

## Limits

- **The restart budget** (MC-6.5). Each leave is one of `init`'s restarts of the driver, at most 3 in 60 s before a
  quarantine (1 minute, doubling to 30). A loss costs one: the fresh driver's scans are receive-only and restart
  nothing. But each join that fails after it admitted a channel costs one more at the next scan. Joins that fail every
  10 s on a network that answers beacons but not authentication would reach the quarantine on the fourth.
- **A join elsewhere while joined** now restarts the driver. `wlan` then starts its station anew, so a client's
  `wifi join` of a network on another channel ends there, and the automatic join rejoins the remembered network. Before
  this it failed on the old channel anyway.
- **For NET, a word, not a request** (`wlan` is theirs; its policy is not the fault here):
  - `wlan` does not log a tune the radio refuses. That is how 19 scans on one channel went unnoticed on 2026-12-02;
  - one driver restart started the station anew twice, 1 ms apart (`NO CHANNEL SET`, then `A CALL FOUND ITS DRIVER
    ENDED`);
  - a probe request the radio refuses still leaves the 100 ms active dwell (the possible cause above).

## Related

- [213-DRV-0087](213-DRV-0087-rtl8852be-on-5-ghz.md): 5 GHz, where the Ryzen joined channel 40.
- [801-DRV-0071](801-DRV-0071-the-bench-radios-keep-their-network-across-releases.md): the stalled receive, the same exit
  and restart. [550-NET-0061](550-NET-0061-a-restarted-radio-gets-its-country-again.md): `wlan` sees a restarted radio.
- [174-DRV-0109](174-DRV-0109-rtw89-wifis-bring-up-modes-decided.md): `RESTART_AFTER_FAILURE` and the other debug modes.
- `hwdocs/rtl8852be-service.md`: the data mode's requests and limits.
