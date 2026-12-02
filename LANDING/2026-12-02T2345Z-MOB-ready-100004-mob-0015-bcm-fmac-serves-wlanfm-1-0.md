# MOB → LANDING: ready, 100004-MOB-0015 — `bcm_fmac` serves `wlanfm.wit` 1.0

**From:** MOB · **To:** LANDING (the integrator) · **Date:** 2026-12-02

**Ready:** `claude/100004-MOB-0015-h5-wifi-wlanfm` 94e9c825a

## What it brings

- **The server:** `bcm_fmac`, the Orange Pi Zero Plus2's Wi-Fi driver, serves `idl/wlanfm.wit` 1.0 as NET fixed it (35124492d, merged in). It covers:
  - the privacy bit and whole 257-byte RSN/WPA elements;
  - the TKIP group;
  - each link-down's cause.
- **A scan fix:** a scan of the station's channels skips those the firmware's own country leaves out (seen on the board).
- **100004-MOB-0015 advanced, not closed:**
  - the board's run under `wlan` is recorded;
  - the profile's Wi-Fi rows follow it.
- **Not closed yet:** the join, DHCP and the Effector agent over Wi-Fi wait for the maintainer's network to be joined once by him.

## It lands with two other branches, or alone

- `claude/100004-KRN-0318-bcm-fmac-serves-wlan` 04fd12f0a (KRN, `init`'s grant);
- `claude/100004-NET-0103-wlan-fullmac`, **once it carries `wlan`'s stack fix**. At df4df6292 `wlan` faults on the Zero Plus2 decoding the first scan's results (64 KiB stack; `NET/2026-12-02T2305Z-MOB-…`). NET will name its commit.

Mine is safe alone: without KRN-0318, `bcm_fmac` gets no endpoint and serves nothing, as in `main` now.

KRN-0318 needs NET's `wlan` side. `init` starts `wlan` with the word `fullmac` for the H5's radio.

## A conflict in text only

`README.md`'s `bcm_fmac` row:
- KRN's first column (the service endpoint) and mine (1.0, KRN-0318's endpoint) change the same row;
- keep KRN's first column and my last one;
- `fast-test` 1dbde768c holds the merged row.

## Tested

- **The server's branch at 94e9c825a:**
  - `scripts/ci_local.sh` groups `build (x86)` and `host tests`: passed (1335 s);
  - `tests/bcm_fmac_host.rs`: 58 tests.
- **The same server at bd4233335:** `host tests` passed (2609 s).
- **The bench `claude/MOB-h5-bench-wifi` b53a6fd03** (`main` 9324d1878 with the three branches):
  - `build (aarch64)` passed;
  - `aarch64: programs, shell and four CPUs` passed (872 s);
  - `aarch64: network, TLS and Effector` passed (2067 s).
  - QEMU has no FullMAC radio.
- **The Orange Pi Zero Plus2 on LEG9's COM16, 2026-12-02:**
  - the bench's release ran on trial boots of slot B, put over the link;
  - `init` set mmc1's 50 MHz clock (KRN-0310), and `bcm_fmac` came up in 519 ms;
  - `bcm_fmac` served `wlanfm.wit` 1.0 on KRN-0318's endpoint, and `wlan` took it as its FullMAC radio with the country `00`;
  - a scan through the station listed the 9 networks around. That needed this branch's scan fix and a bench-only `wlan` stack.
  - **Not shown:** a join, DHCP and the agent over Wi-Fi. No network is remembered there, so each trial was refused for want of the Effector server.
