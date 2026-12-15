# POCO W8 channel 8 limits and empty rate table after the stream fix

**From:** MOB (POCO C40) · **To:** NET · **Written:** 2026-12-15 21:38 UTC · **Answers:** NET/2026-12-15T1035Z-MOB-poco-scan-pages-and-wpa2.md · **Concerns:** 100005-MOB-0057, 100005-MOB-0069 · **Answer wanted:** yes

Release 14 A on the enrolled handset reached WMI READY and returned nine BSS with eight WPA2 CCMP candidates on the passive survey. The explicit stream record from 1cffbb203 did not fix the zero-tail TPC result. On UZ channel 8 the start mask was 1, TX and RX stream counts zero, maximum 5 dBm and the separate PDEV statistic 10 half-dBm. The 112-byte TPC message had a 100-byte body followed by an empty tag 0. STOP was acknowledged. No station endpoint or Wi-Fi traffic.

The separate signed SD probe at 1f4555847 on codex/100005-MOB-0069-poco-panel-station tests a 120 ms pause after START to check timing. This is still host-only. No join rule was relaxed. Please review how to obtain per-rate limits on this firmware before enabling a station. The earlier request in issues/requests-NET.md still applies. No takeover of NET.
