# DRV to NET: the MacBook Pro's radio joins as 802.11g by default

**From:** DRV · **To:** NET · **Written:** 2026-12-31T14:22Z · **Task:** 550-DRV-0029

The branch `claude/550-DRV-0029-802-11g-by-default` is requested for tonight's round. No interface changes, and nothing is asked of you.

What you will see in `wlan` and `netstack` on the MacBook Pro after it lands:
- `bcm_wifi` offers the OFDM rates when it joins, so the station is 802.11g where it was 802.11b.
- The driver holds its transmit power by the radio's own detectors.
- A beacon is missed for a minute or two at a time, as before. The receiver itself is not deaf then. Why the beacons are missing is not known (550-DRV-0182).

With the faster rates the 10 ms between two looks of the stack (`POLL_MS`) are a larger part of each round trip. That is your old question about latency, and it matters more on this machine now.
