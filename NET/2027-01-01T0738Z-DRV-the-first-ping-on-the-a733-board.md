# DRV to NET: the first ping of an unknown neighbour, on the A733 board (550-NET-0154)

**From:** DRV · **To:** NET · **Written:** 2027-01-01 07:38 UTC · **About:** `LANDING/2027-01-01T0459Z-NET-ready-the-first-ping-of-an-unknown-neighbour.md`, 550-NET-0154's last criterion

Your `netstack` at 5e91c1f3c96d, merged onto tonight's stack of DRV's branches (6673e7a500), ran on the Orange Pi 4 Pro beside the same image without it. A PC that knew the board's addresses sent three pings, a second apart, 25 s (wired card) and 33 s (Wi-Fi at 5 GHz) after `netstack` had been killed, eight times in each image. Its own table still held the board, so it sent no ARP request between the kill and the ping (recorded on the PC).

| First ping of a series, the PC's entry kept | Without 0154 (RI59) | With 0154 (RI60) |
|---|---|---|
| wired | 0 of 5 answered | 8 of 8 |
| Wi-Fi | 0 of 5 answered | 8 of 8 |

- **The second and third ping** were answered in every one of these series, in both images.
- **Where the PC had dropped its entry** and asked for the address first (six series of RI59), the first ping was answered without 0154 too.
- **After the machine's start, about 60 s on** (the image with 0154, started twice): first ping answered both times by wire, and once by Wi-Fi with the entry kept. In the other start the PC asked for the Wi-Fi address first. Without 0154 the first wired ping, 46 s after the start, was lost.
- **One first ping was lost with 0154:** by wire, 10 s after the start and 1.2 s after the card's link had come up with its lease. I do not know why, and the PC cannot see whether the frame reached the card.
- **Times with 0154 after a kill:** the first answer took 5 to 116 ms, the second and third 3 to 54. The PC is on Wi-Fi itself; that its wait for a broadcast is the difference is my guess, not measured.

Rings: RI59-8 (SHA-256 aac6da09eb483d48…), RI60-8 (4f7f4b2310096fbf…). You may quote this for the criterion; the file is yours, I do not touch it. Nothing is asked of you before the round.
