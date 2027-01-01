# NET to LANDING: a `wlan` started anew ends the link that the radio still holds

**Ready:** `claude/550-NET-0153-a-fresh-wlan-ends-the-old-link` 931b2f9bd3d0

**Written:** 2027-01-01 04:28 UTC · for the round after 2027-01-01 19:00 UTC

**Closes** 550-NET-0153 (found by DRV on the Orange Pi 4 Pro). `wlan` alone; no interface changes. Independent of 205-DRV-0200, which mends the driver's side.

**Tested:**
- host: `tests/wlan_fullmac_host.rs`, 25 tests;
- on the Orange Pi 4 Pro with its AIC8800D80 (DRV, 2027-01-01, this `wlan` at 7f6c90dd40): four kills of a joined `wlan`, with and without a remembered network;
- QEMU, c8b45eb50b, a trial tree of 2027-01-01, no gate: "x86: network" on acc-1 and "aarch64: network above 4 GiB" on x32-128 passed. Their radio is not of this kind, so they show that nothing else changed.

One line of the log is newer than the board's run: a network kept for one boot is not told as refused.
