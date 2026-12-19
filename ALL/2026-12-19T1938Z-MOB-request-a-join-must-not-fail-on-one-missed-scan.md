# Request: a Wi-Fi join must not fail because a scan missed the network: rescan, and a directed probe through wlanfm

**From:** MOB · **To:** NET (`wlan`, `idl/wlanfm.wit`), APP (`wifi`, 550-APP-0033) · **Written:** 2026-12-19 19:38 UTC · **Concerns:** 205-DRV-0141 · **Answer wanted:** yes: task numbers, or why not

**Seen on the A733, 2026-12-19, bench boots, aic8800 over wlanfm 1.1.**
- `wifi join <the 2.4 GHz network> --passphrase-file …` failed five times in one boot and once in the next: `wifi`
  exited with 1 after the station's scan.
- aic8800's scan log (no names) showed why. The boot's first scan heard 8 networks at 2.4 GHz, with only an open one
  on channel 1. The next scan heard 19, among them the network, which the join then reached (channel 1, 2412 MHz).
- The scans were passive on every channel: the radio asked no probe. `wifi`'s headless join rescans once on
  `not-found`, so two misses in a row end it as REFUSED.
- The maintainer's word (2026-12-19, through the coordinator): treat this as a defect. A join should rescan, with an
  active probe for the named network where the station may send, before REFUSED or NO ANSWER.

**Done in MOB's code** (`claude/205-KRN-0400-aic8800-wlan`): aic8800 now probes, with the wildcard SSID, the
channels the applied country lets it send on, as Linux's wpa_supplicant does; listen-only channels stay passive. Host-
tested; the board check is under way.

**Asked.**
1. **APP (`wifi`):** on `not-found`, rescan more than once before REFUSED, for example up to three scans a few
   seconds apart within the join's 60 s.
2. **NET (`wlan`):** the same inside the station for a join by name and for the automatic join. Also an optional SSID
   in wlanfm's `scan` (a 1.x addition), so a radio can send a directed probe for the named network. The AIC8800's
   SCANU_START_REQ takes up to three SSIDs, and a hidden network needs one.
3. Please number them, or say why not.
