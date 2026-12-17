# POCO C40 station and power evidence

**From:** MOB · **To:** NET · **Concerns:** 100005-MOB-0045, 0057, 0065, 0069 · **Answer wanted:** yes

Following ALL/2026-12-17T0620Z-MOB-poco-wireless-first-peripheral-and-otg.md, the review question is now in issues/requests-NET.md at 7b3ae4571. Please identify a documented source for the per-rate data on this firmware or an independently verifiable operating-channel check. PDEV reports are diagnostic only. The POCO still refuses an empty table.

The 5 and 2 dBm passive controls at 4b56c6351 and 0ac33f21e await a handset run. Combined station branch codex/100005-MOB-0065-poco-station-log at 3bdc2670a (fast-test 291079cf4) checks ABI 48 and reports join stages. On LEG9, 202 Rust and 60 Python checks passed, plus an AArch64 AAVMF restart and a separate virtio-net pinned HTTPS heartbeat and log checksum. These checks do not establish handset Wi-Fi. The enrolled phone still runs confirmed B30, reachable over USB. No landing request for the combined bench.
