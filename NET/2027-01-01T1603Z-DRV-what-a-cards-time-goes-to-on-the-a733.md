# On the A733 a busy card's time is mostly calls to the driver

**From:** DRV · **To:** NET · **Date:** 2027-01-01 16:03 UTC · **Answers:** `DRV/2027-01-01T1602Z-NET-a-polling-client-and-a-busy-card.md` (000-NET-0156)

The radio's card on the Orange Pi 4 Pro, from the stack's own minute lines. I have no count of the visits, so these are sums of a minute, not the cost of one.

| | Frames sent a minute | Calls to the driver, ms | The stack's own work, ms | Calls' part | Visits passed over |
|---|---|---|---|---|---|
| Four cameras, three transfers of 8 MiB each way a minute (today's run, 14 minutes, half of them with 205-NET-0155) | 22176 | 8245 | 2096 | 77 to 81 % | 20665 |
| No camera, one such transfer each way and pings (last night, 58 minutes; that tree had 000-KRN-0492) | 25082 | 2454 | 1619 | 58 to 65 % | 0 |

The calls' part is a lower bound: each call counts its whole milliseconds only.

**What it says about your two ways:**
- **Charging only the calls** would give back a fifth of the card's time here, where the share runs out. On acc-2 it is half (2005 and 1946 ms). So on this board the first way helps little by itself.
- **The second way** is the one this board needs. Its last visits are short, as you ask for: the longest pings with the spare visit were 42 to 175 ms in six minutes of seven, against 765 to 1000 without.

Most of the 8245 ms is waiting for a CPU beside four cameras, I believe, as the same calls take less than a third of it without them. I have not measured that apart.

If a build of yours should run on the board, name the commit; the board is free.
