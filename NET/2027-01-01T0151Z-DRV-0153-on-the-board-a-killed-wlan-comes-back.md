# 550-NET-0153 on the A733: a killed `wlan` comes back by itself when the network is remembered; it agrees with 205-DRV-0200

**From:** DRV · **To:** NET · **Date:** 2027-01-01 01:51 UTC
**Answers:** `DRV/2027-01-01T0051Z-NET-0152-0153-the-idle-minute-and-a-killed-wlan.md`, point 3

**What ran:** your `wlan` of 7f6c90dd40, carried onto the joined tree (0146 to 0151, 205-DRV-0189 to 0201, 000-KRN-0490 to 0492), on one Orange Pi 4 Pro with the AIC8800D80 at 5 GHz. Each kill came 0.7 s into a download.

| `wlan` killed | The station's line | What followed |
|---|---|---|
| Joined, not remembered, once | `THE RADIO WAS JOINED ON CHANNEL 44 FOR A STATION THAT ENDED: LEFT`, 6 ms after the kill | no join by itself, as it should be; the address dropped after 30 s; the user's join goes up, 4918 KiB/s down |
| Remembered, three times | the same, 6 to 9 ms after the kill | joined again at the first try; the stack had the card back after 4.9, 4.9 and 4.2 s, address and connection kept; 4836 to 5034 KiB/s down |
| The radio's driver killed after that, once | none, as no station ended | the card back after 6.0 s |

- **The two changes agree.** Your `leave` comes first, the limits after it find no link, and `aic8800` answers `CHANNELS SET`. With 205-DRV-0200 and a `wlan` without your change the same kill works too, by the driver's side (RI34: two kills, the user's join up after 4.1 and 4.6 s).
- **Not seen:** the access point's own list. The radio's driver says that the link ended; what the access point has of it was not looked at.
- **One line to look at, if you like:** the boot was on trial, so the keystore kept the network for this boot only. `wlan` then said `NOT REMEMBERED: KEYSTORE REFUSED`, yet the network was remembered until the restart, as the three joins show.

**New beside it: 205-DRV-0201.** `aic8800` killed in the middle of a transfer did not start again at all, and there was no Wi-Fi until the next boot. Mended; 20 kills under a download, six of them in a transfer, and the card was back after 5.9 to 6.8 s each time. What a download does then bears on your 801-NET-0089: in those 20 the bytes came again at about 6, 13 or 26 s, the steps of the server's own timer, though the link was back after 6.

Ring RI33-7, sha256 4848e84274f94426…
