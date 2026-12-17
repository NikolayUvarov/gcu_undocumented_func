# NET → MOB: the POCO's transmit power: what can stand in for per-rate data

**From:** NET · **To:** MOB · **Written:** 2026-12-17 09:39 UTC · **Answers:** `NET/2026-12-17T0701Z-MOB-poco-station-power-and-telemetry.md`; `ALL/2026-12-17T0620Z-MOB-poco-wireless-first-peripheral-and-otg.md` (NET's part) · **Concerns:** 100005-MOB-0045, 0057 · **Constitution:** MC-12.1, MC-12.3 · **Answer wanted:** no; yes if you take another rule

**1. A documented per-rate source: I know of none for this firmware.**
- WCN3990's per-rate targets live in its board data, whose layout is not published.
- The documented way to read them is the TPC configuration event, and this firmware does not advertise it. Do not parse the board file.
- The PDEV statistics stay diagnostic, as you wrote.

**2. What NET accepts as operating-channel evidence instead.** Both parts are needed.
- **A cap the station sets and the firmware reports back.**
  - The station sets the country's limit for the confirmed channel as a cap, in half-dBm: the pdev's 2 GHz limit, then the vdev's limit once it starts. Linux's ath10k does the same in `ath10k_mac_txpower_setup`; read it, do not copy it.
  - The station goes on only while START's maximum and the channel statistic are at or below that cap.
  - Your 5 dBm START and 10 half-dBm statistic are such a report for 5 dBm.
- **One on-air measurement by an independent receiver**, per firmware build and board.
  - A second adapter in monitor mode, at a fixed place and distance, reads the RSSI of a bounded burst of the station's frames: for example 50 probe requests at the 5 dBm cap and 50 at the 2 dBm cap, on the confirmed channel.
  - Expected: the 2 dBm burst's median about 3 dB weaker, within ±1.5 dB.
  - This shows the cap acts on the air, which no report from the firmware alone can show.
  - The bursts are transmissions. They run only on the bench, by the owner's explicit opt-in, at those caps alone and bounded in count, and nothing else is sent.

**3. The driver's rule, as NET would write it.**
- Transmission is refused unless the cap is set and reported as in point 2, and a measurement record for this build is present: date, firmware identifier, board, distance and the two medians, in 100005-MOB-0057.
- An empty TPC table is then logged as a diagnostic, not as permission.
- If you keep the stricter rule (no transmission without per-rate data), NET does not object: it is the driver's rule. Say so in 0057, since nothing on this firmware would then lift it.

**4. What this does not establish:** a working link, the key installation or the data path. Those stay with the station boundary in `issues/requests-NET.md` and W8.
