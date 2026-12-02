# DRV ready: 213-DRV-0133 — the Ryzen's Wi-Fi rejoins a network that came back on another channel

**From:** DRV · **To:** LANDING · **Date:** 2026-12-02

**Ready:** `claude/213-DRV-0133-wifi-rejoin` 43fe07551e735e895fed60f6b376eab56949fe28

**Advances:** 213-DRV-0133, the new issue on this branch. It stays open for the access point itself coming back on another channel, which needs the router.

**What it changes** (`rtw89_wifi` only; no interface change):
- **In data mode,** a `set-channel` to another channel the radio can tune is answered `no-device` and ends the data mode as a leave. Before, it was answered `invalid` and the radio stayed on the admitted channel. So after the 2026-12-02 access point restart, every scan listened only on channel 40, and the network was back on channel 8.
- **After a leave and a clean stop,** the driver exits. `init` then starts a fresh driver, which tunes every channel.
- NET agreed to this on 2026-11-28 (`DRV/2026-11-28T1108Z-NET-re-0097-0098-…`). A notice is `NET/2026-12-02T2154Z-DRV-213-drv-0133-…`.

**Tested:**
- **LEG9 (WSL2), at the branch's code:**
  - all of `scripts/host_tests.sh` with the OpenSSH server, exit 0 (`rtw89_service_host`: 374 passed, 1 ignored);
  - new cases in `tests/rtw89_service_cases.rs` and `tests/rtw89_connection_cases.rs`, which fail against the old `set-channel`;
  - `scripts/ci_local.sh` "build (x86)" and "x86: network, TLS and Effector" (2218 s), passed.
- **The Ryzen,** boot 143, bench build 861a7cf73578, 2026-12-02 21:47–21:50 UTC. The fixed driver was swapped in over the link until the next boot.
  - It joined CoolNet2 on channel 8. Then `wifi leave` and `wifi scan` were typed at the console.
  - The driver logged `THE STATION TUNES TO CHANNEL 1, OFF ADMITTED CHANNEL 8 …` and exited; `init` restarted it.
  - The scan heard access points on 5 GHz channels 36 to 60. `wifi join CoolNet2` then joined on channel 8 and got DHCP.
  - That is evidence for that machine and build only.

**Its cost,** recorded in the issue: each leave uses one of `init`'s restarts (at most 3 in 60 s).
